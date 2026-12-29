//! Whitewater and a body's thin wall (whitewater_world.rs `crossing`): a
//! glass made of a mesh with no inside holds the spray, foam and bubbles
//! its liquid makes, as it holds the liquid.

use crate::test_scenes::*;
use crate::*;

const BEER: FlipId = FlipId(70);
const WHITE: WhitewaterId = WhitewaterId(90);
/// The glass's radius and height, metres.
const RADIUS: f32 = 0.035;
const HEIGHT: f32 = 0.1;

/// An open cup of `sides` sides: a bottom and a wall, one sheet of
/// triangles each, no thickness.
fn cup(sides: u32) -> (Vec<Vec3>, Vec<[u32; 3]>) {
    let mut points = vec![[0.0; 3]];
    for s in 0..sides {
        let a = s as f32 / sides as f32 * std::f32::consts::TAU;
        points.push([RADIUS * a.cos(), 0.0, RADIUS * a.sin()]);
        points.push([RADIUS * a.cos(), HEIGHT, RADIUS * a.sin()]);
    }
    let mut triangles = Vec::new();
    for s in 0..sides {
        let (a, b) = (1 + 2 * s, 1 + 2 * ((s + 1) % sides));
        triangles.push([0, b, a]);
        triangles.push([a, b, a + 1]);
        triangles.push([b, b + 1, a + 1]);
    }
    (points, triangles)
}

/// A stream poured into the glass for half a second, with lively
/// whitewater, in a box a little wider than the glass.
fn pour(frames: i32) -> Simulation {
    let mut setup = falling_cubes(0, frames);
    setup.bodies.clear();
    setup.colliders.clear();
    let (points, triangles) = cup(32);
    setup.bodies.push(body(2, BodyKind::Static, [0.0; 3]));
    setup.colliders.push(collider(
        BodyId(2),
        ColliderShape::TriMesh { points, triangles },
    ));
    let mut beer = FlipDesc::new(BEER, [-0.045, -0.004, -0.045], [0.045, 0.16, 0.045], 0.004);
    let mut tap = FlipSource::new(
        FlipShape::Sphere { radius: 0.008 },
        Pose::at([0.012, 0.14, 0.0]),
    );
    tap.velocity = [0.0, -1.0, 0.0];
    tap.start = 1;
    tap.end = 12;
    beer.sources.push(tap);
    setup.flips.push(beer);
    setup.whitewaters.push(WhitewaterDesc {
        id: WHITE,
        liquid: BEER,
        trapped_air_rate: 20000.0,
        wave_crest_rate: 2000.0,
        trapped_air_range: [0.5, 3.0],
        speed_range: [0.2, 1.5],
        ..WhitewaterDesc::default()
    });
    let mut sim = Simulation::new(setup).unwrap();
    sim.advance_to(frames, &std::sync::atomic::AtomicBool::new(false), |_| {})
        .unwrap();
    sim
}

/// Spray thrown against the glass's wall, and foam and bubbles riding
/// the beer beside it, used to go straight through the wall: a mesh with
/// no inside holds no point, and that was all the whitewater asked. Out
/// there they fell or lay in the gap outside the glass, where a particle
/// system emitting from the foam lost most of its particles.
#[test]
fn a_thin_walled_glass_holds_its_whitewater() {
    let sim = pour(24);
    let mut made = 0;
    for frame in [6, 12, 18, 24] {
        let state = sim.frame(frame).unwrap().state;
        let w = &state.whitewaters[0];
        let beer = &state.flips[0];
        let out = |p: &Vec3| p[0].hypot(p[2]) > RADIUS + 1.0e-3 && p[1] < HEIGHT;
        let outside = w.positions.iter().filter(|p| out(p)).count();
        let beer_out = beer.positions.iter().filter(|p| out(p)).count();
        println!(
            "frame {frame}: {} whitewater, {outside} outside the glass; beer outside {beer_out}",
            w.len()
        );
        made += w.len();
        assert_eq!(outside, 0, "frame {frame}");
    }
    assert!(made > 1000, "{made}");
}
