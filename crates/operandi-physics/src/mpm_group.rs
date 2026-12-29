//! Material bodies that touch each other share one grid (stage 8,
//! `mpm_world.rs`): multi-material MLS-MPM. Each body hands its own mass,
//! momentum and stress to the same nodes and reads its velocity back with
//! its own law, so a fruit's elastic skin holds its soil flesh, sand rests
//! on snow and water lies on mud. Bodies stepped on grids of their own
//! never met at all.
//!
//! Bodies join when they have the same cell size, both use MLS-MPM and
//! their domain boxes overlap. The shared grid covers the union of their
//! boxes; its walls, friction and adhesion are the group's (*provisional*:
//! a side is open only where every member's is, friction and adhesion are
//! the members' mass-weighted means). A body alone keeps stepping exactly
//! as before (`MpmWorld::step_run`).

use parry3d::math::Vector;

use super::{
    Grid, Held, Hold, MpmRun, MpmWorld, Reached, State, StillContacts, advance_rest, cloth, couple,
    lattice_of,
};
use crate::abort::Abort;
use crate::mpm::{MAX_MPM_GRID_NODES, MAX_MPM_SUBSTEPS, MpmDesc, MpmFrame, MpmSolver};
use crate::results::FrameState;
use crate::rule_fields::Fields;
use crate::values::Values;

/// Bodies stepped on one grid, in id order, and the grid's description.
pub(super) struct Group {
    pub members: Vec<usize>,
    /// The shared grid: the union of the members' boxes, with the group's
    /// walls, friction and adhesion (a member's own for a body alone).
    pub grid: MpmDesc,
}

/// The groups of `runs`, ordered by their first member.
pub(super) fn groups(runs: &[MpmRun]) -> Vec<Group> {
    let mut of: Vec<usize> = (0..runs.len()).collect();
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    for a in 0..runs.len() {
        for b in a + 1..runs.len() {
            if !joins(&runs[a].desc, &runs[b].desc) {
                continue;
            }
            let (ra, rb) = (root(&mut of, a), root(&mut of, b));
            let mut members: Vec<usize> = (0..runs.len())
                .filter(|&i| [ra, rb].contains(&root(&mut of, i)))
                .collect();
            members.sort_unstable();
            if union_desc(runs, &members).is_some() {
                of[ra.max(rb)] = ra.min(rb);
            }
        }
    }
    let mut out: Vec<Group> = Vec::new();
    for (i, run) in runs.iter().enumerate() {
        let r = root(&mut of, i);
        match out.iter_mut().find(|g| g.members[0] == r) {
            Some(g) => g.members.push(i),
            None => out.push(Group {
                members: vec![i],
                grid: run.desc.clone(),
            }),
        }
    }
    for g in &mut out {
        if g.members.len() > 1 {
            g.grid = union_desc(runs, &g.members).expect("checked when joined");
        }
    }
    out
}

/// Whether two bodies can share a grid.
fn joins(a: &MpmDesc, b: &MpmDesc) -> bool {
    let overlap =
        (0..3).all(|k| a.domain_min[k] <= b.domain_max[k] && b.domain_min[k] <= a.domain_max[k]);
    a.cell_size == b.cell_size
        && a.solver == MpmSolver::Mls
        && b.solver == MpmSolver::Mls
        && overlap
}

/// The shared grid of `members`: `None` when it would have too many nodes.
fn union_desc(runs: &[MpmRun], members: &[usize]) -> Option<MpmDesc> {
    let first = &runs[members[0]].desc;
    let mut d = first.clone();
    let mut weight = 0.0f32;
    let (mut friction, mut adhesion) = (0.0f32, 0.0f32);
    for &m in members {
        let r = &runs[m];
        for k in 0..3 {
            d.domain_min[k] = d.domain_min[k].min(r.desc.domain_min[k]);
            d.domain_max[k] = d.domain_max[k].max(r.desc.domain_max[k]);
        }
        for side in 0..6 {
            d.open_sides[side] &= r.desc.open_sides[side];
        }
        d.collide |= r.desc.collide;
        d.push_bodies |= r.desc.push_bodies;
        let kilos = r.mass * r.start.positions.len() as f32;
        weight += kilos;
        friction += r.desc.friction * kilos;
        adhesion += r.desc.adhesion * kilos;
    }
    if weight > 0.0 {
        (d.friction, d.adhesion) = (friction / weight, adhesion / weight);
    }
    let (_, dims) = lattice_of(&d);
    let nodes = dims.iter().try_fold(1usize, |acc, &n| acc.checked_mul(n))?;
    (nodes <= MAX_MPM_GRID_NODES).then_some(d)
}

impl MpmWorld {
    /// Steps the bodies of group `g` (two or more) into the next frame on
    /// one grid. `carried`: the bodies they may push, found for the group.
    pub(super) fn step_group(
        &self,
        g: &Group,
        points: &mut [&mut MpmFrame],
        (before, now): (&FrameState, &FrameState),
        (frame, air, abort): (i32, &Fields, &Abort),
        carried: &mut [couple::Carried],
    ) {
        if abort.asked() {
            return;
        }
        let runs: Vec<&MpmRun> = g.members.iter().map(|&m| &self.runs[m]).collect();
        let gravity: Vec<Vector> = (runs.iter())
            .map(|r| self.gravity * r.desc.gravity_scale)
            .collect();
        let mut substeps = (runs.iter().zip(points.iter()).zip(&gravity))
            .map(|((r, p), &gr)| self.substeps(r, p, gr))
            .max()
            .unwrap_or(1);
        if !carried.is_empty() {
            let calm = (self.frame_seconds / couple::LONGEST_STEP).ceil() as u32;
            substeps = substeps.max(calm).min(MAX_MPM_SUBSTEPS);
        }
        let dt = self.frame_seconds / substeps as f32;
        let mut states: Vec<State> = (runs.iter().zip(points.iter()))
            .map(|(r, p)| State::from_frame(p, r, true))
            .collect();
        let held: Vec<Held> = (points.iter().zip(&states))
            .map(|(p, s)| Held::of(p, s))
            .collect();
        let mut grid = Grid::new(&g.grid);
        grid.still = StillContacts::new(&self.colliders, (before, now), grid.dims);
        let mut reached = Reached::new(grid.size);
        let d = &g.grid;
        let hold = Hold {
            friction: d.friction,
            grip: d.adhesion * d.cell_size * d.cell_size * dt,
            dt,
        };
        let mut posed = Vec::new();
        for k in 0..substeps {
            if abort.asked() {
                return;
            }
            let t = (k + 1) as f32 / substeps as f32;
            for s in &mut states {
                s.swell.ease(t);
            }
            posed.clear();
            if d.collide {
                self.pose_colliders(before, now, t, &mut posed);
            }
            let own = self.pose_carried(carried, before, t, &mut posed);
            let values: Vec<&Values> = points.iter().map(|p| &p.values).collect();
            let step = Substep {
                runs: &runs,
                values: &values,
                gravity: &gravity,
                hold,
                posed: &posed,
                own: &own,
                air,
                frame,
                t,
            };
            self.group_substep(&step, (&mut grid, &mut reached), &mut states, carried);
            for (((r, s), p), h) in runs
                .iter()
                .zip(&mut states)
                .zip(points.iter_mut())
                .zip(&held)
            {
                h.put_back(s);
                advance_rest(r, s, p, dt);
            }
        }
        for ((r, s), p) in runs.iter().zip(states).zip(points.iter_mut()) {
            s.write_to(p, &r.law);
        }
    }

    /// One substep of a group on its shared grid: forces and gravity on
    /// every member's points, P2G of every member, one grid update, then
    /// each member reads its velocity back with its own law and is kept
    /// out of bodies and inside the grid.
    fn group_substep(
        &self,
        step: &Substep,
        (grid, reached): (&mut Grid, &mut Reached),
        states: &mut [State],
        carried: &mut [couple::Carried],
    ) {
        let dt = step.hold.dt;
        let members = step.runs.iter().zip(states.iter_mut()).zip(step.values);
        for (((r, s), values), &gravity) in members.zip(step.gravity) {
            if !self.forces.is_empty() {
                self.push_with_forces(r, s, (values, step.air), (step.frame, step.t, dt));
            }
            self.soak(r, s, dt);
            // Each body falls by its own gravity, so the nodes get none.
            for v in &mut s.v {
                *v += gravity * dt;
            }
        }
        grid.follow_all(states);
        grid.clear_around_all(states, reached);
        for (r, s) in step.runs.iter().zip(states.iter()) {
            grid.scatter(r, s, dt);
        }
        let colliders = &self.colliders;
        grid.update(reached, Vector::ZERO, step.hold, step.posed, colliders);
        let friction = step.hold.friction;
        self.meet(
            (grid, reached),
            carried,
            (step.own, step.posed),
            (friction, dt),
            1.0,
        );
        for (r, s) in step.runs.iter().zip(states.iter_mut()) {
            let walls = self.cloth_walls(r, step.t * self.frame_seconds - dt);
            let from = cloth::from_of(walls.as_ref(), s);
            grid.gather(r, s, dt);
            self.keep_out_of_bodies(r, s, step.posed, &grid.lattice());
            if let (Some(w), Some(from)) = (&walls, &from) {
                self.stop_at_cloth(r, s, from, (w, dt));
            }
            self.push_out_of_carried(r, s, carried, step.own, dt);
            grid.keep_inside(&mut s.x);
        }
        couple::advance_carried(carried, dt);
    }

    /// The movers a group may push: those near any member's points, found
    /// as for one body of all of them (the first member that pushes
    /// bodies gives the settings).
    pub(super) fn carry_group(
        &self,
        g: &Group,
        points: &[&mut MpmFrame],
        frames: (&FrameState, &FrameState),
        movers: &[couple::Mover],
    ) -> Vec<couple::Carried> {
        let Some(&lead) = g.members.iter().find(|&&m| {
            let d = &self.runs[m].desc;
            d.push_bodies && d.collide
        }) else {
            return Vec::new();
        };
        let mut all = MpmFrame::default();
        for p in points {
            all.positions.extend_from_slice(&p.positions);
            all.velocities.extend_from_slice(&p.velocities);
        }
        self.carry(&self.runs[lead], &all, frames, movers)
    }
}

/// What a group's substep works with.
struct Substep<'a> {
    runs: &'a [&'a MpmRun],
    /// Each member's simulation values, for forces that scale by one.
    values: &'a [&'a Values],
    gravity: &'a [Vector],
    hold: Hold,
    posed: &'a [super::Posed],
    own: &'a [Vec<super::Posed>],
    /// The smoke Flow forces read.
    air: &'a Fields<'a>,
    frame: i32,
    t: f32,
}

impl Grid {
    /// [`Grid::follow`] for several bodies' points at once.
    fn follow_all(&mut self, states: &mut [State]) {
        if self.open.iter().all(|o| !o) {
            return;
        }
        let mut x: Vec<Vector> = states.iter().flat_map(|s| s.x.iter().copied()).collect();
        let mut v: Vec<Vector> = states.iter().flat_map(|s| s.v.iter().copied()).collect();
        self.follow(&mut x, &mut v);
        let mut at = 0;
        for s in states {
            let n = s.x.len();
            s.x.copy_from_slice(&x[at..at + n]);
            s.v.copy_from_slice(&v[at..at + n]);
            at += n;
        }
    }

    /// [`Grid::clear_around`] for several bodies' points at once.
    fn clear_around_all(&mut self, states: &[State], reached: &mut Reached) {
        let lattice = self.lattice();
        reached.fit(lattice.size);
        for s in states {
            reached.mark(&lattice, &s.x);
        }
        reached.spread(lattice.size[1]);
        self.clear(reached);
    }
}
