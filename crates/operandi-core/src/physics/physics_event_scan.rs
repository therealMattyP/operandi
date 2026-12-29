//! The events of the simulated frames, kept by frame (`Editor::
//! physics_events`, physics_runtime.rs). A frame's events are read from
//! the cache once, and again only when the frame or the one before it
//! was simulated again. Looking through every frame after each newly
//! simulated one cost more than simulating them: 8000 resting boxes
//! over 240 frames took 11 s of looking next to 5 s of stepping.
use std::collections::BTreeMap;
use std::ops::RangeInclusive;

use operandi_physics as op;

use crate::physics_forces::{EventKind, PhysicsEvent};

/// The events of `solver`'s step into `frame`, read from its cache:
/// impacts of at least `min_impulse` N·s that the frame before didn't
/// have, and constraints that broke. Contacts and broken constraints
/// only, never the points. Nothing for a frame the cache doesn't hold.
pub(crate) fn frame_events(
    solver: u64,
    sim: &op::Simulation,
    frame: i32,
    min_impulse: f64,
) -> Vec<PhysicsEvent> {
    let Some(now) = sim.frame_bodies(frame) else {
        return Vec::new();
    };
    let before = sim.frame_bodies(frame - 1);
    let event = |kind, at| PhysicsEvent {
        solver,
        frame: i64::from(frame),
        kind,
        at,
    };
    op::events_between(before, now, min_impulse as f32)
        .into_iter()
        .filter_map(|ev| match ev {
            op::SimEvent::Impact {
                bodies,
                point,
                impulse,
            } => {
                let kind = EventKind::Impact {
                    bodies: bodies.map(|b| b.0),
                    impulse: f64::from(impulse),
                };
                Some(event(kind, point.map(f64::from)))
            }
            op::SimEvent::Broke { constraint } => {
                let joint = sim.setup().constraints.iter().find(|c| c.id == constraint);
                let at = joint.map_or([0.0; 3], |c| c.frame.position.map(f64::from));
                let kind = EventKind::Broke {
                    constraint: constraint.0,
                };
                Some(event(kind, at))
            }
            _ => None,
        })
        .collect()
}

/// One frame's events and what they were read from.
struct FrameEvents {
    /// The cache's stamp of the frame before, if it holds one, and of
    /// the frame (`Simulation::frame_stamp`).
    stamps: (Option<u64>, u64),
    events: Vec<PhysicsEvent>,
}

/// One solver's events by frame.
#[derive(Default)]
struct SolverEvents {
    /// The setup they were read with: a broken constraint's place comes
    /// from it.
    setup: u64,
    frames: BTreeMap<i32, FrameEvents>,
}

/// Every solver's events as last read.
#[derive(Default)]
pub(crate) struct EventScan {
    /// The impulse floor they were read at.
    min_impulse: f64,
    solvers: BTreeMap<u64, SolverEvents>,
}

impl EventScan {
    /// Before a pass over the solvers: forgets what was read at another
    /// impulse floor, and the solvers `still_there` doesn't hold.
    pub fn keep(&mut self, min_impulse: f64, still_there: impl Fn(u64) -> bool) {
        if self.min_impulse != min_impulse {
            self.min_impulse = min_impulse;
            self.solvers.clear();
        }
        self.solvers.retain(|&solver, _| still_there(solver));
    }

    /// Adds `solver`'s events over `frames` to `out`, in frame order.
    /// `stamp` is the cache's stamp of a frame, `None` for one it doesn't
    /// hold. `read` reads one frame's events from the cache; it is asked
    /// only for a frame whose stamp, or the stamp of the frame before,
    /// isn't the one its events were read at.
    pub fn solver(
        &mut self,
        solver: u64,
        setup: u64,
        frames: RangeInclusive<i32>,
        stamp: impl Fn(i32) -> Option<u64>,
        mut read: impl FnMut(i32) -> Vec<PhysicsEvent>,
        out: &mut Vec<PhysicsEvent>,
    ) {
        let kept = self.solvers.entry(solver).or_default();
        if kept.setup != setup {
            kept.setup = setup;
            kept.frames.clear();
        }
        kept.frames.retain(|frame, _| frames.contains(frame));
        let mut before = stamp(frames.start() - 1);
        for frame in frames {
            let now = stamp(frame);
            let Some(at) = now else {
                kept.frames.remove(&frame);
                before = now;
                continue;
            };
            let stamps = (before, at);
            let known = kept.frames.get(&frame).is_some_and(|f| f.stamps == stamps);
            if !known {
                let events = read(frame);
                kept.frames.insert(frame, FrameEvents { stamps, events });
            }
            out.extend_from_slice(&kept.frames[&frame].events);
            before = now;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The event `read` makes up for `frame` at `stamp`: its constraint
    /// number tells which stamp it was read at.
    fn made(solver: u64, frame: i32, stamp: u64) -> PhysicsEvent {
        PhysicsEvent {
            solver,
            frame: i64::from(frame),
            kind: EventKind::Broke { constraint: stamp },
            at: [0.0; 3],
        }
    }

    /// One pass over solver 5's frames 2..=4 with the cache's `stamps`
    /// (by frame, from frame 1): the events and the frames read.
    fn pass(
        scan: &mut EventScan,
        setup: u64,
        stamps: [Option<u64>; 4],
    ) -> (Vec<PhysicsEvent>, Vec<i32>) {
        let stamp = |frame: i32| stamps[(frame - 1) as usize];
        let (mut out, mut read) = (Vec::new(), Vec::new());
        scan.keep(0.5, |solver| solver == 5);
        scan.solver(
            5,
            setup,
            2..=4,
            stamp,
            |frame| {
                read.push(frame);
                vec![made(5, frame, stamp(frame).unwrap())]
            },
            &mut out,
        );
        (out, read)
    }

    #[test]
    fn a_frame_is_read_again_only_when_it_or_the_one_before_changed() {
        let mut scan = EventScan::default();
        let (all, read) = pass(&mut scan, 9, [Some(1), Some(2), Some(3), None]);
        assert_eq!(read, [2, 3]);
        assert_eq!(all, [made(5, 2, 2), made(5, 3, 3)]);
        // A newly simulated frame: only it is read.
        let (all, read) = pass(&mut scan, 9, [Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!(read, [4]);
        assert_eq!(all, [made(5, 2, 2), made(5, 3, 3), made(5, 4, 4)]);
        // Nothing new: nothing is read, the events are the same.
        let (again, read) = pass(&mut scan, 9, [Some(1), Some(2), Some(3), Some(4)]);
        assert_eq!((again, read), (all, vec![]));
        // Frame 3 simulated again: it and the frame after it, whose
        // new contacts are told against it.
        let (all, read) = pass(&mut scan, 9, [Some(1), Some(2), Some(7), Some(4)]);
        assert_eq!(read, [3, 4]);
        assert_eq!(all, [made(5, 2, 2), made(5, 3, 7), made(5, 4, 4)]);
    }

    #[test]
    fn a_frame_the_cache_lost_loses_its_events() {
        let mut scan = EventScan::default();
        pass(&mut scan, 9, [Some(1), Some(2), Some(3), Some(4)]);
        let (all, read) = pass(&mut scan, 9, [Some(1), Some(2), None, Some(4)]);
        // Frame 4 has no frame before it now: every contact is new.
        assert_eq!(read, [4]);
        assert_eq!(all, [made(5, 2, 2), made(5, 4, 4)]);
    }

    #[test]
    fn another_setup_floor_or_solver_reads_everything_again() {
        let stamps = [Some(1), Some(2), Some(3), Some(4)];
        let mut scan = EventScan::default();
        pass(&mut scan, 9, stamps);
        assert_eq!(pass(&mut scan, 10, stamps).1, [2, 3, 4], "another setup");
        scan.keep(0.25, |_| true);
        assert_eq!(pass(&mut scan, 10, stamps).1, [2, 3, 4], "another floor");
        scan.keep(0.5, |solver| solver != 5);
        assert_eq!(pass(&mut scan, 10, stamps).1, [2, 3, 4], "the solver went");
    }
}
