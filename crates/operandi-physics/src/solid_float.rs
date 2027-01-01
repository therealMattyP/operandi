//! What liquid does to a solid soft body (`solid_tets.rs`): it floats by
//! the water its volume displaces. A thin sheet's lift is its area times
//! its thickness wherever the liquid is (`cloth_liquid.rs`), but a solid
//! pushes the liquid out of its own voxels (`flip_cloth.rs`), so there is
//! no water where its inner points are. Each point stands for a share of
//! the body's volume instead, and is lifted by the weight of that much
//! liquid while it is under the liquid's surface beside the body, fading
//! over a voxel round the surface. Points under it are also dragged
//! towards the liquid's velocity there, so a body bobs and settles. This
//! takes the place of the sheet's lift, drag and skin pressure: the
//! pressure the liquid's walls (`flip_cloth.rs`) gave the skin on top of
//! the volume's lift threw a floating cube about. The liquid still can't
//! flow through the skin.
//!
//! Own design (Archimedes' principle on the body's points, the surface
//! read off the liquid round it). Points in order: the same input gives
//! the same bits.

use parry3d::math::Vector;

use crate::cloth_liquid::LiquidField;

/// How fast the liquid brings an under point to its own velocity, per
/// second: a body dropped in settles in about a second, not at once.
const DRAG_RATE: f32 = 4.0;
/// Shorter than this a length counts as none.
const TINY: f32 = 1.0e-12;

/// The solid being stepped, as the liquid meets it.
pub(crate) struct Body<'a> {
    /// Per point, the volume of the body it stands for, m³.
    pub displaced: &'a [f32],
    pub mass: &'a [f32],
    pub inv_mass: &'a [f32],
}

/// Adds the liquid's lift and drag on each point over `h` seconds to its
/// velocity change `dv`, against `gravity`.
pub(crate) fn float(
    field: &LiquidField,
    body: &Body,
    (x, v): (&[Vector], &[Vector]),
    gravity: Vector,
    h: f32,
    dv: &mut [Vector],
) {
    let free = (0..x.len()).filter(|&i| body.inv_mass[i] > 0.0 && body.displaced[i] > 0.0);
    let Some((lo, hi)) = free
        .clone()
        .map(|i| (x[i], x[i]))
        .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
    else {
        return;
    };
    let Some(level) =
        (field.level_round(lo, hi).into_iter()).max_by(|a, b| a.density.total_cmp(&b.density))
    else {
        return;
    };
    for i in free {
        // The voxels' y is up, as the liquid's own surface is.
        let depth = level.height - x[i].y;
        let under = (depth / level.dx + 0.5).clamp(0.0, 1.0);
        if under <= 0.0 {
            continue;
        }
        let m = body.mass[i].max(TINY);
        let lift = -gravity * (level.density * body.displaced[i] * under / m);
        let rel = v[i] + dv[i] + lift * h - level.velocity;
        // Implicit: the share of the relative velocity it takes away.
        let rate = DRAG_RATE * under;
        dv[i] += lift * h - rel * (rate * h / (1.0 + rate * h));
    }
}
