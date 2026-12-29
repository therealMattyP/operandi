//! The solid voxels and body distances a still domain keeps
//! (`flip_solid_cache.rs`) are the ones each step's box would work out
//! itself, and bodies that move get worked out anew.

use crate::flip_level::node_distances;
use crate::flip_seed::PlacedCollider;
use crate::flip_solid_cache::{At, SolidCache};
use crate::particle_world::blend;
use crate::results::{BodyState, FrameState};
use crate::setup::{BodyId, Pose, Velocity};
use crate::smoke_advect::Dims;
use crate::smoke_window::Window;
use crate::smoke_world::{SmokeCollider, Solids, mark_solids, vector};
use rapier3d::geometry::SharedShape;
use rapier3d::math::{Pose as RPose, Rotation, Vector};
use std::sync::Arc;

/// Voxels of 1/16 m from a corner on that grid, so a box's corner is the
/// domain's place exactly and both reckon the same positions.
const DX: f32 = 1.0 / 16.0;

fn domain() -> Dims {
    Dims {
        n: [24, 20, 22],
        dx: DX,
        origin: [-12.0 * DX, 0.0, -11.0 * DX],
    }
}

/// The box `n` voxels big at voxel `lo` of the domain, and its grid.
fn cut(lo: [usize; 3], n: [usize; 3]) -> (Window, Dims) {
    let window = Window { lo, n };
    (window, window.dims(&domain()))
}

/// A tilted block on body 1 and a ball on body 2, `shift` m along x.
fn colliders(shift: f32) -> Vec<SmokeCollider> {
    let tilt = Rotation::from_axis_angle(Vector::new(0.0, 0.0, 1.0), 0.4);
    vec![
        SmokeCollider {
            body: BodyId(1),
            shape: SharedShape::cuboid(0.3, 0.08, 0.25),
            offset: RPose::from_parts(vector([shift, 0.3, 0.0]), tilt),
        },
        SmokeCollider {
            body: BodyId(2),
            shape: SharedShape::ball(0.17),
            offset: RPose::from_parts(vector([0.25 + shift, 0.8, 0.1]), Default::default()),
        },
    ]
}

fn state(linear: [f32; 3]) -> FrameState {
    let body = |id: u64| BodyState {
        id: BodyId(id),
        pose: Pose::IDENTITY,
        velocity: Velocity {
            linear,
            angular: [0.0; 3],
        },
        asleep: false,
    };
    FrameState {
        frame: 1,
        bodies: vec![body(1), body(2)],
        broken: Vec::new(),
        flips: Vec::new(),
        particles: Vec::new(),
        cloths: Vec::new(),
        mpms: Vec::new(),
        smokes: Vec::new(),
        whitewaters: Vec::new(),
        worlds: Vec::new(),
        shapes: Vec::new(),
        body_values: Default::default(),
        constraint_values: Default::default(),
    }
}

fn placed(colliders: &[SmokeCollider], linear: [f32; 3]) -> Vec<PlacedCollider<'_>> {
    colliders
        .iter()
        .map(|c| PlacedCollider {
            collider: c,
            pose: c.offset,
            aabb: c.shape.compute_aabb(&c.offset),
            centre: c.offset.translation,
            linear: vector(linear),
            angular: Vector::ZERO,
            thin: false,
            votes: None,
        })
        .collect()
}

/// The colliders as a step `t` of the way from `s` to `s` places them
/// (`FlipWorld::placed`).
fn blended<'a>(colliders: &'a [SmokeCollider], s: &FrameState, t: f32) -> Vec<PlacedCollider<'a>> {
    colliders
        .iter()
        .map(|c| {
            let body = s.body(c.body).expect("a body");
            let body_pose = blend(body, body, t);
            let pose = body_pose * c.offset;
            PlacedCollider {
                collider: c,
                aabb: c.shape.compute_aabb(&pose),
                pose,
                centre: body_pose.translation,
                linear: Vector::ZERO,
                angular: Vector::ZERO,
                thin: false,
                votes: None,
            }
        })
        .collect()
}

/// What a box works out by itself (`FlipWorld::solids`, `solid_faces`).
fn worked_out(d: &Dims, colliders: &[SmokeCollider], s: &FrameState) -> Solids {
    let mut solids = Solids {
        solid: vec![false; d.cells()],
        velocity: vec![[0.0; 3]; d.cells()],
        matter: Vec::new(),
    };
    mark_solids(colliders, d, s, s, 1.0, &mut solids);
    solids
}

#[test]
fn a_box_cut_from_the_still_domain_gets_what_it_would_work_out() {
    let colliders = colliders(0.0);
    let s = state([0.0; 3]);
    let at = At {
        colliders: &colliders,
        before: &s,
        now: &s,
        t: 1.0,
    };
    let bodies = placed(&colliders, [0.0; 3]);
    let cache = SolidCache::default();
    // Boxes whose sides cut through both bodies, and the whole domain
    // (bigger than the tests' whole-domain limit, so each gets a region
    // around it); the first one's region holds the second, which keeps it,
    // and the third reaches past it.
    let mut first = None;
    for (lo, n) in [
        ([5, 3, 4], [11, 9, 10]),
        ([6, 4, 5], [10, 8, 9]),
        ([12, 10, 6], [12, 10, 16]),
        ([0, 0, 0], domain().n),
    ] {
        let (window, d) = cut(lo, n);
        let still = cache
            .still(&domain(), &window, &bodies, &at)
            .expect("nothing moves");
        let own = worked_out(&d, &colliders, &s);
        assert!(own.solid.iter().any(|&s| s), "the box {lo:?} holds a body");
        let kept = still.solids(&window);
        assert_eq!(kept.solid, own.solid, "box {lo:?}");
        assert_eq!(kept.velocity, own.velocity, "box {lo:?}");
        let nodes = still.nodes(&d, &window, &kept.solid);
        assert_eq!(nodes, node_distances(&d, &own.solid, &bodies), "box {lo:?}");
        // The rest of the step finds the same one kept.
        let again = cache.kept(&domain(), &window).expect("kept");
        assert!(Arc::ptr_eq(&still, &again));
        match &first {
            None => first = Some(still),
            Some(first) if lo == [6, 4, 5] => {
                assert!(Arc::ptr_eq(first, &still), "worked out again");
            }
            Some(first) => assert!(!Arc::ptr_eq(first, &still), "past the region"),
        }
    }
}

#[test]
fn moving_bodies_are_worked_out_every_step() {
    let colliders = colliders(0.0);
    let s = state([0.5, 0.0, 0.0]);
    let at = At {
        colliders: &colliders,
        before: &s,
        now: &s,
        t: 1.0,
    };
    let bodies = placed(&colliders, [0.5, 0.0, 0.0]);
    let cache = SolidCache::default();
    let whole = Window::whole(&domain());
    assert!(cache.still(&domain(), &whole, &bodies, &at).is_none());
    assert!(cache.kept(&domain(), &whole).is_none());
}

#[test]
fn bodies_standing_still_somewhere_new_are_worked_out_again() {
    let s = state([0.0; 3]);
    let cache = SolidCache::default();
    let (window, d) = cut([2, 1, 3], [18, 16, 15]);
    let mut last: Option<Vec<bool>> = None;
    for shift in [0.0, 3.0 * DX] {
        let colliders = colliders(shift);
        let at = At {
            colliders: &colliders,
            before: &s,
            now: &s,
            t: 1.0,
        };
        let bodies = placed(&colliders, [0.0; 3]);
        let still = cache
            .still(&domain(), &window, &bodies, &at)
            .expect("nothing moves");
        let kept = still.solids(&window);
        assert_eq!(kept.solid, worked_out(&d, &colliders, &s).solid);
        assert_ne!(Some(&kept.solid), last.as_ref(), "the bodies moved");
        last = Some(kept.solid);
    }
    // Another domain is another grid: worked out for it.
    let colliders = colliders(0.0);
    let at = At {
        colliders: &colliders,
        before: &s,
        now: &s,
        t: 1.0,
    };
    let bodies = placed(&colliders, [0.0; 3]);
    let (_, other) = cut([0; 3], [12, 10, 11]);
    let whole = Window::whole(&other);
    let still = cache
        .still(&other, &whole, &bodies, &at)
        .expect("nothing moves");
    assert_eq!(
        still.solids(&whole).solid,
        worked_out(&other, &colliders, &s).solid
    );
}

/// `s` with every body at a turned and shifted pose.
fn posed(mut s: FrameState, position: [f32; 3]) -> FrameState {
    let half = 0.35f32 / 2.0;
    let axis = [0.48f32, 0.6, 0.64];
    let rotation = [
        axis[0] * half.sin(),
        axis[1] * half.sin(),
        axis[2] * half.sin(),
        half.cos(),
    ];
    for body in &mut s.bodies {
        body.pose = Pose { position, rotation };
    }
    s
}

#[test]
fn still_bodies_are_kept_all_through_a_frame() {
    // Each step blends the two frames' poses at its own `t`, which rounds
    // a little differently at some (`t` 0.83 turns body 2 one bit further
    // than the rest); still bodies are still at all of them.
    let colliders = colliders(0.0);
    let s = posed(state([0.0; 3]), [0.03, 0.01, -0.02]);
    let window = Window::whole(&domain());
    let cache = SolidCache::default();
    let mut first: Option<Arc<_>> = None;
    for t in [0.1, 0.37, 0.5, 0.83, 1.0] {
        let at = At {
            colliders: &colliders,
            before: &s,
            now: &s,
            t,
        };
        let bodies = blended(&colliders, &s, t);
        let still = cache
            .still(&domain(), &window, &bodies, &at)
            .expect("nothing moves");
        match &first {
            None => first = Some(still),
            Some(first) => assert!(Arc::ptr_eq(first, &still), "worked out again at {t}"),
        }
    }
}

#[test]
fn a_body_somewhere_else_the_frame_before_moves() {
    let colliders = colliders(0.0);
    let before = posed(state([0.0; 3]), [0.0; 3]);
    let now = posed(state([0.0; 3]), [DX, 0.0, 0.0]);
    let at = At {
        colliders: &colliders,
        before: &before,
        now: &now,
        t: 0.5,
    };
    let cache = SolidCache::default();
    let whole = Window::whole(&domain());
    let bodies = placed(&colliders, [0.0; 3]);
    assert!(cache.still(&domain(), &whole, &bodies, &at).is_none());
    assert!(cache.kept(&domain(), &whole).is_none());
}
