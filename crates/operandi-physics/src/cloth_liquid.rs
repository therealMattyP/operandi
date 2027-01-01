//! What liquid does to cloth (`ClothDesc::push_bodies` and
//! `FlipDesc::push_bodies` both on): a sheet that lands on water floats or
//! sinks slowly, a flag in a current streams with it, a sail dragged
//! through water is held back. The other way round, the cloth as a wall
//! the liquid can't flow through, is in `flip_cloth.rs`.
//!
//! The liquid steps first, so the cloth meets the liquid as this frame
//! leaves it: its particles, counted per voxel with their mean velocity.
//! Each cloth point under water is dragged towards the liquid's velocity,
//! hard across the cloth and gently along it, and the water it displaces
//! (its share of the cloth's area times the thickness) lifts it. The drag
//! is taken implicitly, so a light sheet in fast water reaches the water's
//! speed and no further, however long the substep.
//!
//! Own design. Points in order, voxels looked up by key: the same input
//! gives the same bits.

use std::collections::HashMap;

use parry3d::math::Vector;

use crate::flip::{FlipDesc, FlipId};
use crate::results::FrameState;

/// Drag across the cloth, as for a flat plate.
const DRAG_ACROSS: f32 = 1.0;
/// Drag along the cloth (skin friction), much less.
const DRAG_ALONG: f32 = 0.05;
/// How wet a point is where it is at the liquid's surface (the voxel
/// shares go from 1 under water to 0 a voxel above it).
const SURFACE_SHARE: f32 = 0.5;
/// A surface flatter than this (share per voxel) shows no way out of the
/// liquid: the point is deep under it.
const LEAST_SLOPE: f32 = 0.1;
/// Shorter than this a length counts as none.
const TINY: f32 = 1.0e-12;

/// A liquid that cloth meets: which one, its voxel size, how many
/// particles fill a voxel and its density, kg/m³.
#[derive(Clone, Copy, Debug)]
pub(crate) struct LiquidOf {
    pub flip: FlipId,
    pub dx: f32,
    pub per_cell: f32,
    pub density: f32,
}

impl LiquidOf {
    /// The liquids of `descs` that push bodies, so cloth too.
    pub fn of(descs: &[FlipDesc]) -> Vec<LiquidOf> {
        (descs.iter())
            .filter(|d| d.push_bodies && d.collide && d.voxel_size > 0.0)
            .map(|d| LiquidOf {
                flip: d.id,
                dx: d.voxel_size,
                per_cell: d.particles_per_cell.max(1) as f32,
                density: d.density,
            })
            .collect()
    }
}

/// One liquid's particles, per voxel: how many and their summed velocity.
struct Counted {
    of: LiquidOf,
    cells: HashMap<[i32; 3], (f32, Vector)>,
}

/// The liquids as the cloth meets them this frame.
#[derive(Default)]
pub(crate) struct LiquidField {
    liquids: Vec<Counted>,
}

/// What the liquid is at a point: how much of it is there (0 dry to 1
/// under water), how it moves and its density, kg/m³.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Wet {
    pub share: f32,
    pub velocity: Vector,
    pub density: f32,
}

impl LiquidField {
    /// The liquids `of` from the particles in `now`.
    pub fn new(of: &[LiquidOf], now: &FrameState) -> LiquidField {
        LiquidField::of_frames(of, &now.flips)
    }

    /// The liquids `of` from their particles in `flips`.
    pub fn of_frames(of: &[LiquidOf], flips: &[crate::flip::FlipFrame]) -> LiquidField {
        let liquids = (of.iter())
            .filter_map(|&l| {
                let frame = flips.iter().find(|f| f.flip == l.flip)?;
                let mut cells: HashMap<[i32; 3], (f32, Vector)> = HashMap::new();
                for (p, v) in frame.positions.iter().zip(&frame.velocities) {
                    let key = (Vector::from_array(*p) / l.dx)
                        .floor()
                        .as_ivec3()
                        .to_array();
                    let cell = cells.entry(key).or_insert((0.0, Vector::ZERO));
                    cell.0 += 1.0;
                    cell.1 += Vector::from_array(*v);
                }
                (!cells.is_empty()).then_some(Counted { of: l, cells })
            })
            .collect();
        LiquidField { liquids }
    }

    pub fn is_empty(&self) -> bool {
        self.liquids.is_empty()
    }

    /// Each liquid with its particles per voxel: how many and their summed
    /// velocity.
    pub fn counted(&self) -> impl Iterator<Item = (LiquidOf, &HashMap<[i32; 3], (f32, Vector)>)> {
        self.liquids.iter().map(|l| (l.of, &l.cells))
    }

    /// The liquid at `x`, trilinear between voxel centres; the wettest of
    /// the liquids there.
    pub fn at(&self, x: Vector) -> Wet {
        let mut best = Wet {
            share: 0.0,
            velocity: Vector::ZERO,
            density: 0.0,
        };
        for l in &self.liquids {
            let (share, count, momentum) = l.sample(x);
            if share > best.share && count > TINY {
                best = Wet {
                    share: share.min(1.0),
                    velocity: momentum / count,
                    density: l.of.density,
                };
            }
        }
        best
    }

    /// The shortest step from `x` out of the liquid it is in to its
    /// surface (the middle of the surface voxels), along the way the
    /// liquid thins; `None` above the surface, or deep under it where no
    /// way out shows.
    pub fn way_out(&self, x: Vector) -> Option<Vector> {
        let (l, share) = (self.liquids.iter())
            .map(|l| (l, l.sample(x).0.min(1.0)))
            .fold(None, |best: Option<(&Counted, f32)>, l| match best {
                Some(b) if b.1 >= l.1 => Some(b),
                _ => Some(l),
            })?;
        if share <= SURFACE_SHARE {
            return None;
        }
        let d = 0.5 * l.of.dx;
        let along = |a: usize| {
            let e = Vector::AXES[a] * d;
            (l.sample(x + e).0.min(1.0) - l.sample(x - e).0.min(1.0)) / (2.0 * d)
        };
        let slope = Vector::new(along(0), along(1), along(2));
        let steep = slope.length();
        if steep * l.of.dx < LEAST_SLOPE {
            return None;
        }
        let depth = ((share - SURFACE_SHARE) / steep).min(l.of.dx);
        Some(-slope / steep * depth)
    }
}

impl LiquidField {
    /// Where each liquid's surface stands round the box `lo`..`hi`: the
    /// highest water in the ring of voxel columns just round it,
    /// from a voxel under the box to two over it, with that water's mean
    /// velocity and its density. A floating body pushed its own voxels
    /// dry, so the level is read off the water beside it.
    pub fn level_round(&self, lo: Vector, hi: Vector) -> Vec<Level> {
        (self.liquids.iter())
            .filter_map(|l| l.level_round(lo, hi))
            .collect()
    }
}

/// A liquid's surface round a body (`LiquidField::level_round`).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Level {
    pub height: f32,
    pub velocity: Vector,
    pub density: f32,
    pub dx: f32,
}

impl Counted {
    fn level_round(&self, lo: Vector, hi: Vector) -> Option<Level> {
        let dx = self.of.dx;
        let cell = |v: f32| (v / dx).floor() as i32;
        let (x0, x1) = (cell(lo.x) - 1, cell(hi.x) + 1);
        let (z0, z1) = (cell(lo.z) - 1, cell(hi.z) + 1);
        let (y0, y1) = (cell(lo.y) - 1, cell(hi.y) + 2);
        let mut best: Option<(f32, [i32; 3])> = None;
        // In key order, so the same particles give the same level.
        // Only the ring of columns beside the body: water that leaked in
        // or splashed on top of it isn't the surface it floats in.
        let beside = |k: &[i32; 3]| !((x0 + 1..x1).contains(&k[0]) && (z0 + 1..z1).contains(&k[2]));
        let mut keys: Vec<&[i32; 3]> = (self.cells.keys())
            .filter(|k| (x0..=x1).contains(&k[0]) && (z0..=z1).contains(&k[2]))
            .filter(|k| (y0..=y1).contains(&k[1]) && beside(k))
            .collect();
        keys.sort();
        for key in keys {
            let share = (self.cells[key].0 / self.of.per_cell).min(1.0);
            if share < SURFACE_SHARE {
                continue;
            }
            let top = (key[1] as f32 + share) * dx;
            if best.is_none_or(|(h, _)| top > h) {
                best = Some((top, *key));
            }
        }
        let (height, key) = best?;
        let (n, momentum) = self.cells[&key];
        Some(Level {
            height,
            velocity: momentum / n.max(TINY),
            density: self.of.density,
            dx,
        })
    }
}

impl Counted {
    /// The liquid at `x`, trilinear between voxel centres: its share of
    /// the space (each voxel at most full), particles and momentum.
    fn sample(&self, x: Vector) -> (f32, f32, Vector) {
        let g = x / self.of.dx - Vector::splat(0.5);
        let base = g.floor();
        let f = g - base;
        let base = base.as_ivec3();
        let (mut share, mut count, mut momentum) = (0.0f32, 0.0f32, Vector::ZERO);
        for corner in 0..8 {
            let step = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
            let weight: f32 = (0..3)
                .map(|a| if step[a] == 1 { f[a] } else { 1.0 - f[a] })
                .product();
            let key = [0, 1, 2].map(|a| base[a] + step[a]);
            if let Some(&(n, sum)) = self.cells.get(&key) {
                share += weight * (n / self.of.per_cell).min(1.0);
                count += weight * n;
                momentum += sum * weight;
            }
        }
        (share, count, momentum)
    }
}

/// Each point's share of the cloth's area and its normal (area weighted).
fn areas_and_normals(triangles: &[[u32; 3]], x: &[Vector]) -> (Vec<f32>, Vec<Vector>) {
    let mut area = vec![0.0f32; x.len()];
    let mut normal = vec![Vector::ZERO; x.len()];
    for t in triangles {
        if t.iter().any(|&i| i as usize >= x.len()) {
            continue;
        }
        let [a, b, c] = t.map(|i| x[i as usize]);
        let cross = (b - a).cross(c - a);
        for &i in t {
            area[i as usize] += cross.length() / 6.0;
            normal[i as usize] += cross;
        }
    }
    (
        area,
        normal.into_iter().map(|n| n.normalize_or_zero()).collect(),
    )
}

/// The cloth being stepped, as the liquid meets it.
pub(crate) struct Sheet<'a> {
    pub triangles: &'a [[u32; 3]],
    /// Per point, the impulse the liquid's pressure gave it this frame
    /// (`flip_cloth.rs`), handed out evenly over the substeps.
    pub pressed: &'a [Vector],
    pub substeps: u32,
    pub thickness: f32,
    pub mass: &'a [f32],
    pub inv_mass: &'a [f32],
}

/// Adds what the liquid does to each point over `h` seconds to its
/// velocity change `dv`: its pressure across the cloth (the weight of
/// water resting on it, the water holding up a floating sheet), the drag
/// towards the liquid's velocity and the lift of the water the cloth's
/// thickness displaces, against `gravity`.
pub(crate) fn wet_cloth(
    field: &LiquidField,
    sheet: &Sheet,
    (x, v): (&[Vector], &[Vector]),
    gravity: Vector,
    h: f32,
    dv: &mut [Vector],
) {
    let share = 1.0 / sheet.substeps.max(1) as f32;
    for (i, push) in sheet.pressed.iter().enumerate().take(dv.len()) {
        let change = *push * (sheet.inv_mass[i] * share);
        let size = change.length();
        if size <= TINY {
            continue;
        }
        // The pressure moves a light cloth no faster than the liquid
        // there goes its way: a sheet landing flat on water took the
        // whole impulse that stops the water under it and flew off.
        let way = change / size;
        let speed = (v[i] + dv[i]).dot(way);
        let most = field.at(x[i]).velocity.dot(way).max(speed).max(0.0);
        dv[i] += way * size.min((most - speed).max(0.0) + gravity.length() * h);
    }
    if field.is_empty() {
        return;
    }
    let (area, normal) = areas_and_normals(sheet.triangles, x);
    for i in 0..x.len() {
        if sheet.inv_mass[i] <= 0.0 || area[i] <= TINY {
            continue;
        }
        let wet = field.at(x[i]);
        if wet.share <= 0.0 {
            continue;
        }
        let m = sheet.mass[i].max(TINY);
        // Counted from the middle of the surface voxels on: the voxel
        // shares fade over a voxel above the water, and a light sheet
        // floated on that fringe, a voxel too high.
        let under = ((wet.share - SURFACE_SHARE) / (1.0 - SURFACE_SHARE)).clamp(0.0, 1.0);
        let lift = -gravity * (wet.density * area[i] * sheet.thickness * under / m);
        // Drag on the velocity after this substep's other changes.
        let rel = v[i] + dv[i] + lift * h - wet.velocity;
        let n = normal[i];
        let across = n * rel.dot(n);
        let along = rel - across;
        let drag = |part: Vector, coefficient: f32| {
            let rate = wet.density * coefficient * part.length() * area[i] * wet.share / m;
            // Implicit: the share of the relative velocity it takes away.
            part * (rate * h / (1.0 + rate * h))
        };
        dv[i] += lift * h - drag(across, DRAG_ACROSS) - drag(along, DRAG_ALONG);
    }
}
