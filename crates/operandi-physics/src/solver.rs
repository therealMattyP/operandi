//! The solver interface. Core never sees it: it talks to
//! [`crate::Simulation`], which drives a solver frame by frame and keeps
//! the cache. Rapier was the solver through stage 1; AVBD joins it behind
//! the same trait (`SolverSettings::method`), and later solvers follow.

use crate::error::Result;
use crate::mpm_world::{Mover, Pushed};
use crate::results::{Contact, FrameState};
use crate::setup::{SimSetup, SolverMethod};
use crate::shape_cache::ShapeCache;

/// Which code made a simulation's frames. The CPU path is the reference:
/// same scene, same result on every machine. A GPU path gives the same
/// result on the same machine and driver, and stays within a stated
/// tolerance across machines; so a cache records which one made it, and a
/// GPU result never silently stands in for a CPU one (Jason, 2026-12-05).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ComputePath {
    #[default]
    Cpu,
    Gpu {
        /// The graphics card, as its driver names it.
        device: String,
        /// The driver version; "same machine" includes it.
        driver: String,
    },
}

/// What a solver knows at the end of a frame.
#[derive(Clone, Debug, PartialEq)]
pub struct SolvedFrame {
    pub state: FrameState,
    /// Contacts touching at the end of the frame, sorted by body pair.
    pub contacts: Vec<Contact>,
}

/// A solver: steps whole frames and can save and restore its full state.
///
/// `restore` of a `snapshot` taken after frame `n`, followed by stepping,
/// must give bit for bit the same frames as stepping on from `n` without
/// the round trip. The stepper relies on it for resuming.
pub trait Solver: Send {
    /// A short name, stored in the cache file.
    fn name(&self) -> &'static str;
    /// Which path computes the frames, stored in the cache file. Every
    /// solver has an exact CPU path; a GPU one says so here.
    fn compute_path(&self) -> ComputePath {
        ComputePath::Cpu
    }
    /// Advances one whole frame (all its substeps) to `frame`.
    fn step_frame(&mut self, frame: i32) -> Result<SolvedFrame>;
    /// The dynamic bodies as they are now, for a material that may push
    /// them.
    fn movers(&self) -> Vec<Mover>;
    /// Moves bodies on by what a material did to them, in order.
    fn push(&mut self, pushes: &[Pushed]);
    /// The state as it is now, labelled `frame`.
    fn current(&self, frame: i32) -> SolvedFrame;
    /// Attaches (or takes away) the user's step hook (hooks.rs).
    fn set_hook(&mut self, hook: Option<std::sync::Arc<dyn crate::hooks::StepHook>>);
    /// Reads, for each Flow force, the smoke's air around each dynamic
    /// body where it is now (`air`: domain, centre of mass and reach to
    /// velocity, `None` outside the domain); the force pushes the body
    /// with that air through the next frame. Not kept in a snapshot: the
    /// stepper reads it again before every frame.
    fn read_air(&mut self, air: &crate::forces::AirAt);
    /// Forces (newtons) and their moments about each body's centre of
    /// mass (newton metres) that push dynamic bodies through the next
    /// frame: a liquid's lift, worked out ahead (`flip_lift.rs`), which
    /// the liquid then gives the bodies less. Not kept in a snapshot: the
    /// stepper sets them again before every frame.
    fn read_lift(
        &mut self,
        lifts: &[(crate::setup::BodyId, crate::setup::Vec3, crate::setup::Vec3)],
    );
    /// Everything needed to carry on later from exactly here.
    fn snapshot(&self) -> Result<Vec<u8>>;
    /// Goes back to a snapshot this solver (with the same setup) made.
    fn restore(&mut self, snapshot: &[u8]) -> Result<()>;
    /// Holds a dynamic body where it is (`active` false: it moves no more,
    /// others still meet it) or lets it simulate again (values.rs
    /// `active`). Not kept in a snapshot: the stepper sets it again before
    /// every frame.
    fn set_active(&mut self, body: crate::setup::BodyId, active: bool);
    /// The dynamic bodies' values (`ids` in the order of `values`) that
    /// forces with Scale by Value read through the next frame. Not kept in
    /// a snapshot: the stepper sets them again before every frame.
    fn set_force_values(&mut self, ids: &[crate::setup::BodyId], values: &crate::values::Values);
    /// Gives a constraint the settings of `desc` (its own id, bodies and
    /// frame; only its numbers and modes change) and turns it on or off,
    /// from the next step on (constraint_drive.rs); `wake` wakes its
    /// bodies when anything changed. A broken constraint stays broken
    /// and a bond in a compound is left alone. The stepper sets it again
    /// after every restore.
    fn set_constraint(
        &mut self,
        desc: &crate::constraint::ConstraintDesc,
        enabled: bool,
        wake: bool,
    );
    /// Gives a body (one with `BodyDesc::reshape`) the convex hull of
    /// `points`, in its own frame, as its collider, with its mass spread
    /// as the setup says. Only Rapier can.
    fn reshape(&mut self, body: crate::setup::BodyId, points: &[crate::setup::Vec3]) -> Result<()> {
        let _ = points;
        Err(crate::error::PhysicsError::Solver(format!(
            "body {} changes its shape, which only the Rapier solver can do",
            body.0
        )))
    }
}

/// The solver the setup asks for, at its start frame.
pub fn new_solver(setup: &SimSetup) -> Result<Box<dyn Solver>> {
    new_solver_reusing(setup, &mut ShapeCache::default())
}

/// [`new_solver`], taking built mesh shapes from `shapes` and leaving this
/// setup's there for the next start.
pub(crate) fn new_solver_reusing(
    setup: &SimSetup,
    shapes: &mut ShapeCache,
) -> Result<Box<dyn Solver>> {
    Ok(match setup.settings.method {
        SolverMethod::Avbd => Box::new(crate::avbd_solver::AvbdSolver::new(setup, shapes)?),
        _ => Box::new(crate::rapier_solver::RapierSolver::new(setup, shapes)?),
    })
}
