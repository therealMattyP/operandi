//! Extensions of the cloth world: a solver that shares cloth's points,
//! substeps, collisions and attachments and adds its own constraints or
//! energies (rods for hair, tetrahedra for volumetric soft bodies).
//!
//! A cloth lists its extensions in [`ClothDesc::extensions`] by kind; a
//! new kind adds one line to [`KINDS`] and nothing else outside its own
//! files. Each extension is made once per cloth when the cloth world is
//! built, may add points, triangles and lines to the cloth then
//! ([`ClothExtension::prepare`]), and makes a fresh
//! [`ClothExtensionFrame`] at the start of every frame for its scratch
//! (warm starts across substeps and sweeps). Nothing is carried from one
//! frame to the next except the cloth's points, so a resumed frame steps
//! the same as one stepped through.
//!
//! An extension may also ask the cloth world itself for three things:
//! the cloth's per-point `stiffness` and `restScale` values each frame
//! ([`ClothExtension::driven`]), points carried on others that collide
//! through them ([`ClothExtension::carried`], with points that don't
//! touch bodies, [`ClothExtension::touches_bodies`]), and the volume each
//! point displaces in liquid ([`ClothExtension::displaced`]). A cloth
//! whose extensions ask none of them takes none of these paths.
//!
//! Where it is called within a substep:
//! 1. the velocity changes and the free move (`x += v h`), pins, holds,
//! 2. the springs: XPBD projections, or VBD sweeps that also add
//!    [`ClothExtensionFrame::vbd_point`]'s energy per point,
//! 3. keep volume, keep shape, tethers,
//! 4. [`ClothExtensionFrame::after_constraints`], then carried points go
//!    where their carriers have them,
//! 5. attachment limits, drive pulls, strain limit, self-contact, body
//!    contact, other cloths; then `v = (x - prev) / h`.
//!
//! Operandi's own code.

use std::sync::Arc;

use parry3d::math::Matrix;
use rapier3d::math::Vector;
use serde::{Deserialize, Serialize};

use crate::cloth::{ClothDesc, ClothId};
use crate::error::{PhysicsError, Result};

/// One extension of a cloth: its kind and the kind's own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ClothExtensionDesc {
    pub kind: String,
    #[serde(default)]
    pub desc: serde_json::Value,
}

impl ClothExtensionDesc {
    pub fn new<T: Serialize>(kind: &str, settings: &T) -> ClothExtensionDesc {
        ClothExtensionDesc {
            kind: kind.to_string(),
            desc: serde_json::to_value(settings).unwrap_or_default(),
        }
    }

    /// The settings as the kind's own type.
    pub fn read<T: for<'de> Deserialize<'de>>(&self) -> Result<T> {
        serde_json::from_value(self.desc.clone())
            .map_err(|e| PhysicsError::InvalidSetup(format!("cloth extension {}: {e}", self.kind)))
    }
}

/// What an extension does to its cloth. Every method has a default that
/// does nothing, so a kind writes only what it needs.
pub trait ClothExtension: Send + Sync {
    /// Once, before the cloth's springs, masses and pins are worked out:
    /// may add points (at the end), triangles and lines. The points added
    /// are part of the cloth from then on (its frames, its cache).
    fn prepare(&mut self, _desc: &mut ClothDesc) -> Result<()> {
        Ok(())
    }

    /// The cloth's own stretch and bend springs are left out (XPBD and
    /// VBD): the extension's energy or constraints hold the points.
    fn replaces_springs(&self) -> bool {
        false
    }

    /// Each point's mass, kg: given the cloth's own (from its triangles'
    /// area and lines' length) to add to or overwrite. Pinned points stay
    /// pinned whatever their mass.
    fn masses(&self, _desc: &ClothDesc, _mass: &mut [f32]) {}

    /// Point pairs that join the cloth's edges: the strain limit,
    /// tethers, self-contact neighbours and, unless
    /// [`replaces_springs`](Self::replaces_springs), its stretch springs
    /// take them too.
    fn extra_edges(&self) -> Vec<[u32; 2]> {
        Vec::new()
    }

    /// This extension with the points where `gone` is true burnt away:
    /// `None` keeps it as it is.
    fn cut(&self, _gone: &dyn Fn(u32) -> bool) -> Option<Arc<dyn ClothExtension>> {
        None
    }

    /// Whether the cloth may still step on the graphics card, which runs
    /// none of the hooks below: only for an extension that changes the
    /// cloth in `prepare` and `masses` alone.
    fn on_gpu(&self) -> bool {
        false
    }

    /// The spectral radius for Chebyshev acceleration of the VBD sweeps
    /// (Wang 2015, as in the VBD paper), 0 to 1; `None` sweeps plainly.
    /// With several extensions asking, the smallest wins.
    fn chebyshev(&self) -> Option<f32> {
        None
    }

    /// This extension for one frame of the cloth's per-point `stiffness`
    /// and `restScale` values (`None` where the cloth has no such value
    /// this frame; 1 as set, 0 lets go): `None` keeps it as it is.
    fn driven(
        &self,
        _stiffness: Option<&[f32]>,
        _rest_scale: Option<&[f32]>,
    ) -> Option<Arc<dyn ClothExtension>> {
        None
    }

    /// Points the extension carries on others (a detailed mesh riding in
    /// a coarse cage): the cloth world doesn't move them itself (no
    /// inverse mass), puts each where its carriers have it after the
    /// constraints, and lets it collide with bodies through them.
    fn carried(&self) -> Vec<Carried> {
        Vec::new()
    }

    /// Whether point `i` collides with bodies itself; a cage's corners,
    /// reaching past the mesh it carries, don't.
    fn touches_bodies(&self, _i: usize) -> bool {
        true
    }

    /// Per point, the volume of the body it stands for, m³: liquid then
    /// lifts the cloth by that volume (`solid_float.rs`) in place of a
    /// sheet's area times its thickness. `None` for a sheet.
    fn displaced(&self) -> Option<Vec<f32>> {
        None
    }

    /// The scratch for one frame, from the points where the frame starts.
    fn frame(&self, x: &[Vector]) -> Box<dyn ClothExtensionFrame + '_>;
}

/// A point carried on others ([`ClothExtension::carried`]): it is at
/// `Σ weights[k] x[by[k]]`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Carried {
    pub point: u32,
    pub by: [u32; 4],
    pub weights: [f32; 4],
}

/// One frame of an extension: its scratch lives here and goes with the
/// frame.
pub trait ClothExtensionFrame {
    /// VBD: the extension's force (minus the energy's gradient), 3x3
    /// Hessian (kept positive semi-definite) and energy at point `i` if it
    /// were at `at`, the others at `x`. Weighed into the point's Newton
    /// step and its backtracking. `None` when it has nothing at `i`.
    fn vbd_point(
        &mut self,
        _i: usize,
        _at: Vector,
        _x: &[Vector],
    ) -> Option<(Vector, Matrix, f32)> {
        None
    }

    /// VBD: how far point `i` may move in one Newton step, if the
    /// extension bounds it (a point without springs is otherwise free).
    fn reach(&self, _i: usize) -> Option<f32> {
        None
    }

    /// VBD: point `i` was moved (a step was taken, or the sweep was
    /// accelerated); `x` is where all points are now.
    fn moved(&mut self, _i: usize, _x: &[Vector]) {}

    /// Every substep after the springs, volume, shape and tethers, before
    /// attachments, strain limit and collisions; XPBD and VBD alike.
    fn after_constraints(&mut self, _s: &mut ClothSubstep) {}
}

/// One substep as [`ClothExtensionFrame::after_constraints`] sees it.
pub struct ClothSubstep<'a> {
    pub cloth: ClothId,
    /// The frame being stepped into, and how far through it the substep
    /// ends (0 to 1].
    pub frame: i32,
    pub t: f32,
    /// The substep's length, seconds.
    pub h: f32,
    /// Where the points are; move them to project.
    pub x: &'a mut [Vector],
    /// Where they were when the substep began: the velocity becomes
    /// `(x - prev) / h` at its end.
    pub prev: &'a [Vector],
    pub mass: &'a [f32],
    /// 0 for points that don't move (pinned, held).
    pub inv_mass: &'a [f32],
}

/// Makes an extension of a kind from its settings.
pub type MakeExtension = fn(&ClothExtensionDesc) -> Result<Box<dyn ClothExtension>>;

/// One kind of cloth extension.
pub struct Kind {
    /// The name a cloth lists it by. Never changes once a file can hold
    /// it.
    pub name: &'static str,
    pub make: MakeExtension,
}

/// Every registered kind. One line per kind.
pub static KINDS: &[Kind] = &[
    Kind {
        name: crate::solid_extension::KIND,
        make: crate::solid_extension::make,
    },
    #[cfg(any(test, feature = "test-worlds"))]
    Kind {
        name: crate::test_worlds::CLOTH_KIND,
        make: crate::test_worlds::make_cloth_extension,
    },
];

/// Makes the extensions `desc` lists, in its order.
pub(crate) fn make_all(desc: &ClothDesc) -> Result<Vec<Box<dyn ClothExtension>>> {
    (desc.extensions.iter())
        .map(|e| match KINDS.iter().find(|k| k.name == e.kind) {
            Some(kind) => (kind.make)(e),
            None => Err(PhysicsError::InvalidSetup(format!(
                "cloth {} has an extension of unknown kind {}",
                desc.id.0, e.kind
            ))),
        })
        .collect()
}

/// The extensions of one cloth, as the cloth world holds them.
pub(crate) type Extensions = Vec<Arc<dyn ClothExtension>>;

/// The frames of a cloth's extensions for one frame.
pub(crate) type Frames<'a> = Vec<Box<dyn ClothExtensionFrame + 'a>>;

pub(crate) fn frames<'a>(extensions: &'a Extensions, x: &[Vector]) -> Frames<'a> {
    extensions.iter().map(|e| e.frame(x)).collect()
}

pub(crate) fn replace_springs(extensions: &Extensions) -> bool {
    extensions.iter().any(|e| e.replaces_springs())
}

/// The radius of Chebyshev acceleration, if any extension asks for it.
pub(crate) fn chebyshev(extensions: &Extensions) -> Option<f32> {
    (extensions.iter())
        .filter_map(|e| e.chebyshev())
        .map(|r| r.clamp(0.0, 0.99))
        .reduce(f32::min)
}

/// Every extension after the constraints of a substep.
pub(crate) fn after_constraints(frames: &mut Frames, s: &mut ClothSubstep) {
    for f in frames.iter_mut() {
        f.after_constraints(s);
    }
}

/// What a cloth's extensions ask of the cloth world itself
/// ([`ClothExtension::carried`], [`touches_bodies`](ClothExtension::touches_bodies),
/// [`displaced`](ClothExtension::displaced)).
#[derive(Clone, Debug, Default)]
pub(crate) struct Extras {
    pub carried: Vec<Carried>,
    /// Per point, true where it doesn't touch bodies; empty when all do.
    pub untouched: Vec<bool>,
    pub displaced: Option<Vec<f32>>,
}

impl Extras {
    /// Whether point `i` collides with bodies itself.
    pub fn touches(&self, i: usize) -> bool {
        !self.untouched.get(i).copied().unwrap_or(false)
    }
}

/// What `extensions` of a cloth of `n` points ask of the world; `None`
/// when none asks anything, so a plain cloth checks nothing more.
pub(crate) fn extras(extensions: &Extensions, n: usize) -> Option<Extras> {
    if extensions.is_empty() {
        return None;
    }
    let carried: Vec<Carried> = (extensions.iter().flat_map(|e| e.carried()))
        .filter(|c| (c.point as usize) < n && c.by.iter().all(|&b| (b as usize) < n))
        .collect();
    let untouched: Vec<bool> = (0..n)
        .map(|i| extensions.iter().any(|e| !e.touches_bodies(i)))
        .collect();
    let untouched = if untouched.contains(&true) {
        untouched
    } else {
        Vec::new()
    };
    let displaced = extensions.iter().find_map(|e| e.displaced());
    let asks = !carried.is_empty() || !untouched.is_empty() || displaced.is_some();
    asks.then_some(Extras {
        carried,
        untouched,
        displaced,
    })
}

/// Puts each carried point where its carriers have it.
pub(crate) fn place_carried(extras: &Extras, x: &mut [Vector]) {
    for c in &extras.carried {
        x[c.point as usize] = (0..4).map(|k| x[c.by[k] as usize] * c.weights[k]).sum();
    }
}
