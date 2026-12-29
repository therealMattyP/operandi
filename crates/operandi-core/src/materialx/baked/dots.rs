//! Stitch Holes' dots (materials/dot_field.rs) baked into an item's UVs.
use super::geometry::Target;
use super::{Baker, Digest, Unbaked};
use crate::bake::{pad, uv_triangle_pixels};
use crate::materials::dot_field::DotField;
use crate::shader_eval::Expr;
use glam::{DMat4, DVec3};

const KIND: &str = "Stitch Holes";
/// Places looked at along each side of a pixel, and averaged: a dot is
/// often no larger than a pixel, and one look would miss some.
const LOOKS: u32 = 4;

/// The world to the dots' space (`Expr::Locator`'s rows).
fn matrix(rows: &[f64; 12]) -> DMat4 {
    let mut all = [0.; 16];
    all[..12].copy_from_slice(rows);
    all[15] = 1.;
    DMat4::from_cols_array(&all).transpose()
}

/// Whether any dot can reach the box round the target.
fn touches(target: &Target, to_dots: DMat4, field: &DotField) -> bool {
    let corner = |k: usize| {
        let pick = |axis: usize| target.bounds[k >> axis & 1][axis];
        let p = DVec3::new(pick(0).into(), pick(1).into(), pick(2).into());
        to_dots.transform_point3(p + target.centre)
    };
    let first = corner(0);
    let (lo, hi) = (1..8)
        .map(corner)
        .fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
    (field.points().iter()).any(|p| {
        let p = DVec3::from(*p);
        p.clamp(lo, hi).distance(p) <= field.radius()
    })
}

impl Baker<'_> {
    pub(super) fn dots(&mut self, of: &Expr, field: &DotField) -> Result<Option<Expr>, Unbaked> {
        // The only place the tree reads them at (stitch_holes.rs).
        let Expr::Locator(rows) = of else {
            return Err("Stitch Holes placed by another texture can't be baked".into());
        };
        let to_dots = matrix(rows);
        let target = self.target()?;
        // Holes on another item: a material shared by many has no need of
        // an empty picture each.
        if !touches(&target, to_dots, field) {
            return Ok(Some(Expr::scalar(0.)));
        }
        let size = self.store.size;
        let mut d = Digest::new(KIND);
        d.digest(target.digest);
        d.word(u64::from(size));
        for v in target.centre.to_array().iter().chain(rows.iter()) {
            d.number(*v);
        }
        d.number(field.radius());
        field.points().iter().flatten().for_each(|v| d.number(*v));
        let id = match self.store.found(KIND, d, size) {
            Some(id) => Some(id),
            None => {
                target.check_overlaps(size)?;
                let make = || strengths(&target, to_dots, field, size);
                self.store.made(KIND, d, size, make)?
            }
        };
        if id.is_some() && f64::from(target.pixel_size(size)) > field.radius() {
            self.note("Stitch Holes are smaller than a pixel of their baked picture, so they blur");
        }
        Ok(id.map(|id| self.in_uvs(id)))
    }
}

fn strengths(target: &Target, to_dots: DMat4, field: &DotField, size: u32) -> Vec<f32> {
    let n = size as usize;
    let (mut sum, mut looks) = (vec![0f32; n * n], vec![0u16; n * n]);
    let fine = size * LOOKS;
    for (t, uv) in target.triangles.iter().zip(&target.uvs) {
        let Some(uv) = uv else { continue };
        uv_triangle_pixels(*uv, fine, fine, |look, [a, b, c]| {
            let (x, y) = (look % fine as usize, look / fine as usize);
            let pixel = y / LOOKS as usize * n + x / LOOKS as usize;
            let p = (t[0] * a + t[1] * b + t[2] * c).as_dvec3() + target.centre;
            sum[pixel] += field.strength(to_dots.transform_point3(p).to_array()) as f32;
            looks[pixel] += 1;
        });
    }
    let covered: Vec<bool> = looks.iter().map(|&n| n > 0).collect();
    let mean = |(s, &n): (&f32, &u16)| if n > 0 { s / f32::from(n) } else { f32::NAN };
    let mut out: Vec<f32> = sum.iter().zip(&looks).map(mean).collect();
    pad(&mut out, &covered, [size; 2], super::PADDING, true);
    out
}
