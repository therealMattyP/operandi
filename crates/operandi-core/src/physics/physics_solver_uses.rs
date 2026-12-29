//! Which kinds of simulation a Dynamics Solver drives, so the solver's
//! tab can say which of its settings apply (Leo, 2026-12-09): Method and
//! Iterations reach only rigid bodies, Substeps rigid bodies and
//! particles, Compute particles and smoke. Cloth, smoke, FLIP liquid and MPM
//! material keep their own step settings on their own items.
use crate::Scene;
use crate::physics_continua::ContinuumKind;
use crate::physics_items::BodyRole;

/// The kinds of simulation a solver has members of.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SolverUses {
    /// Dynamic bodies (an Instancer's copies included).
    pub rigid: bool,
    pub particles: bool,
    pub cloth: bool,
    pub smoke: bool,
    /// Liquid material bodies (FLIP).
    pub flip: bool,
    /// Sand, snow, soil, slurry and jelly (MPM).
    pub mpm: bool,
}

impl SolverUses {
    /// Whether Substeps reaches anything (rigid bodies or particles).
    pub fn steps_shared(&self) -> bool {
        self.rigid || self.particles
    }
    /// Whether it drives something with its own step settings.
    pub fn has_own_steps(&self) -> bool {
        self.cloth || self.smoke || self.flip || self.mpm
    }
}

impl Scene {
    /// What solver `solver` simulates (enabled or not).
    pub fn solver_uses(&self, solver: u64) -> SolverUses {
        let mine = |s: Option<u64>| s == Some(solver);
        let mut uses = SolverUses::default();
        for item in &self.items {
            if let Some(b) = item.physics_body() {
                uses.rigid |= b.role == BodyRole::Dynamic && mine(self.solver_of(item));
            }
            uses.particles |= item.particles().is_some() && mine(self.solver_of_particles(item));
            uses.cloth |= item.cloth().is_some() && mine(self.solver_of_cloth(item));
            uses.smoke |= item.smoke_domain().is_some() && mine(self.solver_of_smoke(item));
            if let Some(c) = item.continuum()
                && mine(self.solver_of_continuum(item))
            {
                uses.flip |= c.kind == ContinuumKind::Liquid;
                uses.mpm |= c.kind != ContinuumKind::Liquid;
            }
        }
        uses
    }
}
