//! Occlusion textures traced into an item's UVs, as the renderer's Ambient
//! Occlusion node traces them (Cycles `kernel/svm/ao.h`, `svm_ao`, at the
//! commit scripts/build-cycles.sh pins; set up by `OC_EXPR_OCCLUSION` in
//! operandi_cycles.cpp): rays spread by the cosine round the shading normal
//! or the chosen direction, turned about for Inside, from the point itself;
//! the value is the share that meets nothing within the distance. Glass and
//! cut-outs stop rays like any polygon.
//!
//! What a picture can't follow: it holds the front of the surface only
//! (a render turns the normal toward the viewer on the back), and what
//! Displacement does to the shapes isn't in it.
use super::geometry::{Occluders, Target};
use super::{Baker, Digest, Unbaked};
use crate::Scene;
use crate::bake::{Surface, cosine_ray, for_each_pixel, pad, rasterise, rotation};
use crate::render_outputs::RenderOutput;
use crate::shader_eval::{AoToward, Expr};
use crate::shader_tree::OutputEffect;
use glam::Vec3;

const KIND: &str = "Occlusion";
/// The renderer's "no limit" (operandi_cycles.cpp `set_ao_distance`).
const UNLIMITED: f32 = 1e10;
/// Down Slope has no way down where the normal points straight up: below
/// this length the sum of the two is rounding. The node's directions are
/// then not numbers, and rays along them meet nothing.
const NO_DIRECTION: f32 = 1e-5;

/// How far rays go for an Occlusion Distance of 0: the renderer's shared
/// distance, which Fast GI sets, else the Ambient Occlusion output.
pub(super) fn shared_distance(scene: &Scene, outputs: &[RenderOutput]) -> f32 {
    let cycles = &scene.render.cycles;
    let set = if cycles.fast_gi {
        cycles.fast_gi_ao_distance
    } else {
        let ao = |o: &&RenderOutput| o.effect == OutputEffect::AmbientOcclusion;
        (outputs.iter().find(ao)).map_or(0., |o| o.settings.occlusion_range)
    };
    if set > 0. { set as f32 } else { UNLIMITED }
}

/// One Occlusion texture's rays.
#[derive(Clone, Copy)]
struct Rays {
    count: u32,
    distance: f32,
    inside: bool,
    toward: AoToward,
}

impl Rays {
    /// The middle of the hemisphere where the shading normal is `n`.
    fn axis(&self, n: Vec3) -> Option<Vec3> {
        let axis = match self.toward {
            AoToward::Normal | AoToward::Reflection => n,
            AoToward::Up => Vec3::Y,
            AoToward::DownSlope => n - Vec3::Y,
        };
        let axis = (axis.length() > NO_DIRECTION).then(|| axis.normalize())?;
        Some(if self.inside { -axis } else { axis })
    }
}

impl Baker<'_> {
    pub(super) fn occlusion(&mut self, part: &Expr) -> Result<Option<Expr>, Unbaked> {
        let Expr::Occlusion {
            distance,
            same_surface,
            inside,
            toward,
            ..
        } = *part
        else {
            return Ok(None);
        };
        if toward == AoToward::Reflection {
            return Err(
                "an Occlusion layer of type Reflection depends on the view, so it can't be baked"
                    .into(),
            );
        }
        let distance = distance as f32;
        // The node gives rays with nowhere to go as open.
        if distance < 0. {
            return Ok(Some(Expr::scalar(1.)));
        }
        let distance = match distance {
            0. => shared_distance(self.scene, &self.geometry.tree().render_outputs()),
            _ => distance,
        };
        let target = self.target()?;
        let occluders = self.geometry.occluders(&target, same_surface, distance)?;
        let rays = Rays {
            count: self.store.rays,
            distance,
            inside,
            toward,
        };
        let size = self.store.size;
        let mut d = Digest::new(KIND);
        d.digest(target.digest);
        d.digest(occluders.digest);
        for w in [size, rays.count, toward.code(), u32::from(inside)] {
            d.word(u64::from(w));
        }
        d.number(f64::from(distance));
        let id = match self.store.found(KIND, d, size) {
            Some(id) => Some(id),
            None => {
                target.check_overlaps(size)?;
                let make = || trace(&target, &occluders, rays, size);
                self.store.made(KIND, d, size, make)?
            }
        };
        if id.is_some() {
            self.note_differences();
        }
        Ok(id.map(|id| self.in_uvs(id)))
    }

    /// Notes what a render shows that the picture can't.
    fn note_differences(&mut self) {
        if self.geometry.has_copies() {
            self.note("copies of an item show the occlusion baked for the item itself");
        }
        if self.geometry.is_displaced() {
            self.note("occlusion is baked on the surface before its displacement");
        }
    }
}

fn trace(target: &Target, occluders: &Occluders, rays: Rays, size: u32) -> Vec<f32> {
    let mesh = occluders.mesh(target);
    let samples = rasterise(&mesh, size, size);
    let own = target.triangles.len() as u32;
    let open = |i: usize, s: &Surface| {
        let Some(axis) = rays.axis(s.nrm) else {
            return 1.;
        };
        let (tangent, bitangent) = axis.any_orthonormal_pair();
        let turn = rotation(i);
        // The polygon the ray starts on never stops it.
        let skip = |t: u32| t == s.tri || (t < own && !occluders.own);
        let free = (0..rays.count).filter(|&r| {
            let d = cosine_ray(r, rays.count, turn);
            let dir = tangent * d.x + bitangent * d.y + axis * d.z;
            !mesh.bvh.blocked(s.pos, dir, rays.distance, skip)
        });
        free.count() as f32 / rays.count as f32
    };
    let mut out = vec![f32::NAN; samples.len()];
    for_each_pixel(&mut out, |i, v| {
        if let Some(s) = &samples[i] {
            *v = open(i, s);
        }
    });
    let covered: Vec<bool> = samples.iter().map(Option::is_some).collect();
    pad(&mut out, &covered, [size; 2], super::PADDING, true);
    out
}
