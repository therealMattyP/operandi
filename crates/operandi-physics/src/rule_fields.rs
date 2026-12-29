//! Fields a rule reads (rules.rs; expr.rs `density(Item)`, ...,
//! `dist(Item)`): what a smoke domain holds where the element is (its
//! density, temperature, fuel and air flow), and how far the element is
//! from a body's surface.
//!
//! The smoke is read as it stands when the rule runs. Every solver steps
//! before the smoke does, so rules read the smoke of the frame before;
//! at the start frame there is none yet. Outside the domain's boxes the
//! smoke reads 0 (still, empty air). A body's distance is the nearest of
//! its colliders, below 0 inside one, measured to the body where the
//! frame has it; a body the frame doesn't have reads [`FAR`].
//!
//! Names and timing are Operandi's own and *provisional* (PHYS-Q30).

use rapier3d::math::{Pose as RPose, Vector};
use rapier3d::prelude::SharedShape;
use serde::{Deserialize, Serialize};

use crate::error::{PhysicsError, Result};
use crate::expr::FieldRead;
use crate::rapier_solver::{rapier_pose, shared_shape};
use crate::results::FrameState;
use crate::rules::RuleDesc;
use crate::setup::{BodyId, SimSetup, Vec3};
use crate::shape_cache::ShapeCache;
use crate::smoke::SmokeId;
use crate::smoke_advect::{Dims, Field, sample};
use crate::smoke_world::{SmokeGrid, SmokeWorld};

/// Refuses a rule field whose smoke domain or body the setup doesn't
/// have.
pub(crate) fn validate(rules: &[RuleDesc], has: impl Fn(FieldSource) -> bool) -> Result<()> {
    for rule in rules {
        if let Some(f) = rule.fields.iter().find(|f| !has(f.source)) {
            return Err(PhysicsError::InvalidSetup(format!(
                "rule {}: {} isn't simulated",
                rule.name, f.name
            )));
        }
    }
    Ok(())
}

/// What `dist()` reads for a body the frame doesn't have, metres: far
/// from everything, so a `dist(Item) < r` test doesn't hold.
pub const FAR: f32 = 1.0e6;

/// Where a field function's item gets its field.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldSource {
    Smoke(SmokeId),
    Body(BodyId),
    /// A liquid (liquid_field.rs).
    Liquid(crate::flip::FlipId),
}

/// An item a rule's field functions name, and where its field is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RuleField {
    pub name: String,
    pub source: FieldSource,
}

/// One collider of a body rules measure to.
struct Collider {
    body: BodyId,
    shape: SharedShape,
    offset: RPose,
}

/// The colliders of the bodies rules measure to, and of the bodies with
/// a temperature that melting material can touch.
pub(crate) struct FieldShapes {
    colliders: Vec<Collider>,
    /// Bodies with a temperature, and that temperature (`mpm_melt.rs`).
    warm: Vec<(BodyId, f32)>,
}

impl FieldShapes {
    /// `None` when no rule measures to a body and no body warms melting
    /// material.
    pub fn new(setup: &SimSetup, shapes: &mut ShapeCache) -> Option<FieldShapes> {
        let melts = setup.mpms.iter().any(|m| m.melting.is_some());
        let warm: Vec<(BodyId, f32)> = (setup.bodies.iter())
            .filter(|b| melts && b.temperature != 0.0 && b.temperature.is_finite())
            .map(|b| (b.id, b.temperature))
            .collect();
        let bodies: Vec<BodyId> = (setup.rules.iter())
            .flat_map(|r| r.fields.iter())
            .filter_map(|f| match f.source {
                FieldSource::Body(b) => Some(b),
                FieldSource::Smoke(_) | FieldSource::Liquid(_) => None,
            })
            .chain(warm.iter().map(|w| w.0))
            .collect();
        if bodies.is_empty() {
            return None;
        }
        let colliders = (setup.colliders.iter())
            .filter(|c| bodies.contains(&c.body))
            .filter_map(|c| {
                let shape = shapes.get_or_build(&c.shape, || shared_shape(&c.shape))?;
                Some(Collider {
                    body: c.body,
                    shape,
                    offset: rapier_pose(c.offset),
                })
            })
            .collect();
        Some(FieldShapes { colliders, warm })
    }

    /// The temperature of the hottest body with one whose surface is at
    /// most `reach` from `at` (or that holds it), or `None` when none is.
    fn touching_temperature(&self, state: &FrameState, at: Vec3, reach: f32) -> Option<f32> {
        (self.warm.iter())
            .filter(|(body, _)| self.distance(state, *body, at) <= reach)
            .map(|w| w.1)
            .reduce(f32::max)
    }

    /// How far `at` is from `body`'s surface where `state` has the body:
    /// below 0 inside one of its colliders.
    fn distance(&self, state: &FrameState, body: BodyId, at: Vec3) -> f32 {
        let Some(found) = state.body(body) else {
            return FAR;
        };
        let pose = rapier_pose(found.pose);
        let p = Vector::new(at[0], at[1], at[2]);
        let mut nearest = FAR;
        for c in self.colliders.iter().filter(|c| c.body == body) {
            let proj = c.shape.project_point(&(pose * c.offset), p, false);
            let d = (p - proj.point).length();
            nearest = nearest.min(if proj.is_inside { -d } else { d });
        }
        nearest
    }
}

/// What rules read fields from, as the step stands now.
#[derive(Clone, Copy, Default)]
pub struct Fields<'a> {
    smoke: Option<(&'a SmokeWorld, &'a [Vec<SmokeGrid>])>,
    shapes: Option<(&'a FieldShapes, &'a FrameState)>,
    /// Where matter fills the smoke's voxels: Flow forces read past it.
    free: Option<&'a crate::smoke_free_air::FreeAir>,
    /// The liquids rules and Liquid Flow forces read (liquid_field.rs).
    liquids: Option<&'a crate::liquid_field::LiquidFields>,
    /// The bodies as the step stands now, for `near()` of a body.
    state: Option<&'a FrameState>,
    /// The centre of each cloth a `near()` follows (`Rules::cloth_centres`).
    centres: &'a [(crate::cloth::ClothId, Vec3)],
}

impl<'a> Fields<'a> {
    /// The smoke of `world` as `grids` hold it, and the bodies of `shapes`
    /// where `state` has them.
    pub(crate) fn new(
        world: Option<&'a SmokeWorld>,
        grids: &'a [Vec<SmokeGrid>],
        shapes: Option<&'a FieldShapes>,
        state: &'a FrameState,
    ) -> Fields<'a> {
        Fields {
            smoke: world.map(|w| (w, grids)),
            shapes: shapes.map(|s| (s, state)),
            free: None,
            liquids: None,
            state: Some(state),
            centres: &[],
        }
    }

    /// These fields, with the liquids `liquids` holds.
    pub(crate) fn with_liquids(
        self,
        liquids: Option<&'a crate::liquid_field::LiquidFields>,
    ) -> Self {
        Fields { liquids, ..self }
    }

    /// How liquid `id` flows at `at` (m/s, world): `None` outside it.
    /// Liquid Flow forces read it (forces.rs).
    pub(crate) fn liquid_flow(&self, id: crate::flip::FlipId, at: Vec3) -> Option<Vec3> {
        self.liquids?.flow(id, at)
    }

    /// These fields, with `near()` of a cloth reading `centres`.
    pub(crate) fn with_centres(self, centres: &'a [(crate::cloth::ClothId, Vec3)]) -> Self {
        Fields { centres, ..self }
    }

    /// Where body `id` is now, if the step has it.
    pub(crate) fn body_position(&self, id: BodyId) -> Option<Vec3> {
        Some(self.state?.body(id)?.pose.position)
    }

    /// The centre of cloth `id`'s points now, if a `near()` follows it.
    pub(crate) fn cloth_centre(&self, id: crate::cloth::ClothId) -> Option<Vec3> {
        (self.centres.iter())
            .find(|(c, _)| *c == id)
            .map(|(_, at)| *at)
    }

    /// These fields, with Flow forces and smoke reads reading the air
    /// past the matter `free` marks (`smoke_free_air.rs`).
    pub(crate) fn with_free_air(self, free: Option<&'a crate::smoke_free_air::FreeAir>) -> Self {
        Fields { free, ..self }
    }

    /// How the air of smoke domain `id` moves at `at` (m/s, world):
    /// `None` outside the domain's box or without smoke; still where no
    /// smoke has been yet. Past the matter where matter fills the voxel
    /// (`smoke_free_air.rs`). Flow forces read it (forces.rs).
    pub(crate) fn flow(&self, id: SmokeId, at: Vec3) -> Option<Vec3> {
        let (world, grids) = self.smoke?;
        match self.free {
            Some(free) => free.flow(world, grids, id, at),
            None => world.flow(grids, id, at),
        }
    }

    /// The highest smoke temperature any domain holds at `at`; 0 (the
    /// ambient air) outside them all or without smoke.
    /// The temperature of the surroundings at `at` for melting material:
    /// a body with a temperature that the point touches (within `reach`),
    /// else the hottest smoke there (0 outside every domain).
    pub(crate) fn surroundings(&self, at: Vec3, reach: f32) -> f32 {
        self.shapes
            .and_then(|(shapes, state)| shapes.touching_temperature(state, at, reach))
            .unwrap_or_else(|| self.hottest_smoke(at))
    }

    pub(crate) fn hottest_smoke(&self, at: Vec3) -> f32 {
        self.smoke
            .map_or(0.0, |(world, grids)| world.hottest(grids, at))
    }

    /// What `source` holds for `read` at `at`.
    pub(crate) fn sample(&self, source: FieldSource, read: FieldRead, at: Vec3) -> f32 {
        match source {
            FieldSource::Smoke(id) => self.smoke.map_or(0.0, |(world, grids)| match self.free {
                Some(free) => free.sample(world, grids, id, read, at),
                None => world.sample(grids, id, read, at),
            }),
            FieldSource::Body(body) => self
                .shapes
                .map_or(FAR, |(shapes, state)| shapes.distance(state, body, at)),
            FieldSource::Liquid(id) => {
                let Some(liquids) = self.liquids else {
                    return if read == FieldRead::Depth {
                        crate::liquid_field::AIR_FAR
                    } else {
                        0.0
                    };
                };
                match read {
                    FieldRead::Depth => liquids.depth(id, at),
                    FieldRead::Flow(a) => liquids.flow(id, at).map_or(0.0, |v| v[a]),
                    _ => 0.0,
                }
            }
        }
    }
}

/// Whether `at` is inside the box of the grid `d`.
pub(crate) fn inside(d: &Dims, at: Vec3) -> bool {
    (0..3).all(|a| {
        let g = (at[a] - d.origin[a]) / d.dx;
        g >= 0.0 && g < d.n[a] as f32
    })
}

/// What one smoke domain (grid `d`, boxes `boxes`) holds for `read` at
/// `at`: a trilinear sample inside the box that holds `at`'s voxel, 0
/// where no box does.
pub(crate) fn sample_boxes(d: &Dims, boxes: &[SmokeGrid], read: FieldRead, at: Vec3) -> f32 {
    let g = [0, 1, 2].map(|a| (at[a] - d.origin[a]) / d.dx);
    if (0..3).any(|a| !(g[a] >= 0.0 && g[a] < d.n[a] as f32)) {
        return 0.0;
    }
    let voxel = g.map(|v| v as usize);
    let Some(grid) = boxes.iter().find(|b| b.window.holds(voxel)) else {
        return 0.0;
    };
    let (data, axis) = match read {
        FieldRead::Density => (&grid.density, None),
        FieldRead::Temperature => (&grid.temperature, None),
        FieldRead::Fuel => (&grid.fuel, None),
        FieldRead::Flow(0) => (&grid.u, Some(0)),
        FieldRead::Flow(1) => (&grid.v, Some(1)),
        FieldRead::Flow(_) => (&grid.w, Some(2)),
        FieldRead::Distance | FieldRead::Depth => return 0.0,
    };
    let size = match axis {
        Some(a) => grid.window.faces(a).n,
        None => grid.window.n,
    };
    let field = Field {
        data,
        size,
        offset: Dims::node_offset(axis),
    };
    let local = [0, 1, 2].map(|a| g[a] - grid.window.lo[a] as f32);
    sample(&field, local)
}
