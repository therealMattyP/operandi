//! Strands (strands.rs): a style that holds, roots that turn with their
//! body, and hair that keeps its volume.

use std::sync::atomic::AtomicBool;

use crate::cloth_tests::{CLOTH, SECOND, cloth, length, run, scene};
use crate::opsim_tests::scratch;
use crate::test_scenes::{body, collider};
use crate::*;
use rapier3d::math::{Rotation, Vector};

/// A straight strand of `segments` lines from `root` along `dir`, `long`
/// metres, as light as a hair.
fn strand(root: Vec3, dir: Vec3, long: f32, segments: u32) -> ClothDesc {
    let points: Vec<Vec3> = (0..=segments)
        .map(|k| {
            let a = long * k as f32 / segments as f32;
            [
                root[0] + dir[0] * a,
                root[1] + dir[1] * a,
                root[2] + dir[2] * a,
            ]
        })
        .collect();
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = (0..segments).map(|i| [i, i + 1]).collect();
    desc.mass_per_length = 0.0005;
    desc.collide = false;
    desc
}

/// How far the tip of a soft strand standing out sideways from a pinned
/// root has dropped after a second, with the style hold `hold`.
fn droop(hold: f32) -> f32 {
    let mut desc = strand([0.0, 1.0, 0.0], [1.0, 0.0, 0.0], 0.1, 20);
    desc.pinned = vec![0, 1];
    // Far too soft to stand out by bending alone.
    desc.bend_compliance = 10.0;
    desc.strands = Some(StrandDesc {
        style_hold: hold,
        style_tip: 0.5,
        ..StrandDesc::default()
    });
    let sim = run(scene(desc, SECOND), SECOND);
    1.0 - cloth(&sim, SECOND).positions[20][1]
}

#[test]
fn a_style_hold_keeps_a_soft_strand_standing_out() {
    let free = droop(0.0);
    let held = droop(0.3);
    println!("tip dropped {free:.4} m free, {held:.4} m held");
    // Measured: 4.6 cm free, 0.9 cm held.
    assert!(free > 0.03, "a soft strand should droop, dropped {free}");
    assert!(
        held < free / 4.0,
        "the style should hold it out, dropped {held}"
    );
}

/// The angle in degrees between straight up and a strand's first piece
/// after its root's body turned a quarter about Z over a second.
fn root_angle(follow: bool) -> f32 {
    use std::f32::consts::FRAC_PI_4;
    let centre = [0.0, 1.0, 0.0];
    let mut desc = strand([0.05, 1.0, 0.0], [1.0, 0.0, 0.0], 0.1, 10);
    desc.gravity_scale = 0.0;
    desc.bend_compliance = 1.0e-6;
    desc.attachments = vec![ClothAttachment {
        body: BodyId(10),
        points: vec![0],
    }];
    desc.strands = Some(StrandDesc {
        roots_follow: follow,
        ..StrandDesc::default()
    });
    let mut setup = scene(desc, SECOND + 5);
    setup.bodies.push(body(10, BodyKind::Kinematic, centre));
    let shape = ColliderShape::Sphere { radius: 0.01 };
    setup.colliders.push(collider(BodyId(10), shape));
    let poses = (1..=SECOND + 5)
        .map(|f| {
            let a = FRAC_PI_4 * ((f - 1) as f32 / SECOND as f32).min(1.0);
            Pose {
                position: centre,
                rotation: [0.0, 0.0, a.sin(), a.cos()],
            }
        })
        .collect();
    setup.kinematic_tracks.push(KinematicTrack {
        body: BodyId(10),
        first_frame: 1,
        poses,
    });
    let p = cloth(&run(setup, SECOND + 5), SECOND + 5).positions;
    let d = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    let up = d[1] / length(p[0], p[2]);
    up.clamp(-1.0, 1.0).acos().to_degrees()
}

#[test]
fn a_root_turns_with_its_body() {
    // The body turns 90°: the strand leaving it along X should leave it
    // along Y. Held by its place alone it is dragged round sideways.
    let free = root_angle(false);
    let follows = root_angle(true);
    println!("root off vertical: {free:.1}° free, {follows:.1}° following");
    assert!(
        follows < 10.0,
        "the root should turn with the body: {follows}°"
    );
    assert!(free > 30.0, "a free root shouldn't: {free}°");
}

/// A strand pinned by its first two points to a surface that carries
/// them a quarter turn about Z round (0, 1, 0) and up 0.2 m over a second,
/// as a skinned head carries its hair: where its root ends up and the
/// angle in degrees between straight up and its first piece.
fn on_a_turning_surface() -> (Vec3, f32) {
    use std::f32::consts::FRAC_PI_4;
    let mut desc = strand([0.05, 1.0, 0.0], [1.0, 0.0, 0.0], 0.1, 10);
    desc.gravity_scale = 0.0;
    desc.bend_compliance = 1.0e-6;
    desc.pinned = vec![0, 1];
    let starts = [desc.points[0], desc.points[1]];
    let frames = (1..=SECOND + 5)
        .map(|f| {
            let share = ((f - 1) as f32 / SECOND as f32).min(1.0);
            let a = FRAC_PI_4 * share;
            let turn = Rotation::from_xyzw(0.0, 0.0, a.sin(), a.cos());
            (starts.iter())
                .map(|p| {
                    let local = Vector::from_array(*p) - Vector::Y;
                    let at = turn * local + Vector::Y * (1.0 + 0.2 * share);
                    Pose {
                        position: at.to_array(),
                        rotation: turn.to_array(),
                    }
                })
                .collect()
        })
        .collect();
    desc.surface = Some(SurfaceTrack {
        points: vec![0, 1],
        first_frame: 1,
        frames,
    });
    desc.strands = Some(StrandDesc::default());
    let p = cloth(&run(scene(desc, SECOND + 5), SECOND + 5), SECOND + 5).positions;
    let up = (p[6][1] - p[0][1]) / length(p[0], p[6]);
    (p[0], up.clamp(-1.0, 1.0).acos().to_degrees())
}

#[test]
fn roots_ride_and_turn_with_a_surface_changing_shape() {
    let (root, angle) = on_a_turning_surface();
    println!("root at {root:?}, {angle:.1}° off vertical");
    let want = [0.0, 1.25, 0.0];
    assert!(
        length(root, want) < 1e-4,
        "the root rides the surface: {root:?}"
    );
    assert!(angle < 10.0, "the strand turns with the surface: {angle}°");
}

/// Hair on a ball: `strands` strands of 24 pieces hanging from the top
/// half, their roots attached and following, a style hold and a volume.
/// Each leaves the ball along its normal and turns down by `lean` (0 to
/// 1) at its tip.
fn hair(strands: usize, lean: f32) -> SimSetup {
    let centre = [0.0, 1.6, 0.0];
    let r = 0.1;
    let mut setup = scene(strand([0.0; 3], [0.0, 1.0, 0.0], 0.1, 1), SECOND);
    setup.cloths.clear();
    setup.bodies.push(body(10, BodyKind::Static, centre));
    let shape = ColliderShape::Sphere { radius: r };
    setup.colliders.push(collider(BodyId(10), shape));
    let segments = 24u32;
    let (mut points, mut lines, mut roots) = (Vec::new(), Vec::new(), Vec::new());
    for s in 0..strands {
        let up = 0.1 + 0.9 * s as f32 / strands as f32;
        let around = s as f32 * 2.399;
        let flat = (1.0 - up * up).sqrt();
        let dir = [flat * around.cos(), up, flat * around.sin()];
        let first = points.len() as u32;
        let (c, n) = (Vector::from_array(centre), Vector::from_array(dir));
        let mut at = c + n * (r + 0.002);
        let step = 0.12 / segments as f32;
        for k in 0..=segments {
            points.push(at.to_array());
            let u = k as f32 / segments as f32;
            at += (n * (1.0 - lean * u) - Vector::Y * (lean * u)).normalize_or(n) * step;
            if k > 0 {
                lines.push([first + k - 1, first + k]);
            }
        }
        roots.push(first);
    }
    let mut desc = ClothDesc::new(ClothId(CLOTH), points, Vec::new());
    desc.lines = lines;
    desc.mass_per_length = 0.0005;
    desc.bend_compliance = 1.0e-3;
    desc.thickness = 0.001;
    desc.attachments = vec![ClothAttachment {
        body: BodyId(10),
        points: roots,
    }];
    desc.strands = Some(StrandDesc {
        twist_compliance: Some(1.0e-2),
        roots_follow: true,
        style_hold: 0.1,
        style_tip: 0.2,
        volume: Some(StrandVolume::default()),
        guides: Vec::new(),
    });
    setup.cloths.push(desc);
    setup
}

#[test]
fn hair_with_every_strand_setting_resumes_from_the_cache_exactly() {
    let setup = hair(40, 0.0);
    let straight = run(setup.clone(), SECOND);
    let c = cloth(&straight, SECOND);
    assert!(c.positions.iter().flatten().all(|v| v.is_finite()));
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("strands").join("s.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(cloth(&loaded, SECOND), c);
}

#[test]
fn hair_stays_out_of_the_head_and_off_its_roots() {
    // Every point stays outside the ball, and no strand stretches.
    let setup = hair(60, 0.0);
    let rest = setup.cloths[0].points.clone();
    let p = cloth(&run(setup, SECOND), SECOND).positions;
    let inside = (p.iter())
        .filter(|x| length(**x, [0.0, 1.6, 0.0]) < 0.099)
        .count();
    assert_eq!(inside, 0, "{inside} points in the head");
    let pieces = rest.len() / 25;
    for s in 0..pieces {
        let (a, b) = (s * 25, s * 25 + 24);
        let now = length(p[a], p[b]);
        let was = length(rest[a], rest[b]);
        assert!(now < was * 1.05, "strand {s} stretched to {now} from {was}");
    }
}

#[test]
fn bad_strand_settings_are_refused() {
    let mut desc = strand([0.0; 3], [1.0, 0.0, 0.0], 0.1, 4);
    desc.strands = Some(StrandDesc {
        style_hold: 2.0,
        ..StrandDesc::default()
    });
    assert!(Simulation::new(scene(desc.clone(), 2)).is_err());
    desc.strands = Some(StrandDesc {
        volume: Some(StrandVolume {
            cell: 0.0,
            ..StrandVolume::default()
        }),
        ..StrandDesc::default()
    });
    assert!(Simulation::new(scene(desc, 2)).is_err());
}

/// Hair on a ball that turns to one side and back, as before strands
/// (rods only), with a style hold, and with a style hold and volume:
/// writes each variant's points at a few frames as JSON into
/// `OPERANDI_STRAND_DUMP` for pictures. Run by hand (`--ignored`).
#[test]
#[ignore = "a showcase scene, run by hand"]
fn hair_showcase_dump() {
    use std::f32::consts::PI;
    let Ok(dir) = std::env::var("OPERANDI_STRAND_DUMP") else {
        return;
    };
    let frames = 3 * SECOND;
    let variants: [(&str, Option<StrandDesc>); 3] = [
        ("rods", None),
        (
            "style",
            Some(StrandDesc {
                roots_follow: true,
                style_hold: 0.15,
                style_tip: 0.15,
                ..StrandDesc::default()
            }),
        ),
        (
            "style_volume",
            Some(StrandDesc {
                roots_follow: true,
                style_hold: 0.15,
                style_tip: 0.15,
                volume: Some(StrandVolume::default()),
                ..StrandDesc::default()
            }),
        ),
    ];
    for (name, strands) in variants {
        let mut setup = hair(400, 0.8);
        setup.settings.frame_end = frames;
        let head = setup
            .bodies
            .iter_mut()
            .find(|b| b.id == BodyId(10))
            .unwrap();
        head.kind = BodyKind::Kinematic;
        let centre = head.start_pose.position;
        let poses = (1..=frames)
            .map(|f| {
                let t = (f - 1) as f32 / SECOND as f32;
                // A quarter turn about Y over the first second, back over the next.
                let a = 0.25 * PI * (PI * t.min(2.0) / 2.0).sin();
                Pose {
                    position: centre,
                    rotation: [0.0, (0.5 * a).sin(), 0.0, (0.5 * a).cos()],
                }
            })
            .collect();
        setup.kinematic_tracks.push(KinematicTrack {
            body: BodyId(10),
            first_frame: 1,
            poses,
        });
        setup.cloths[0].strands = strands;
        setup.cloths[0].bend_compliance = 1.0e-2;
        let started = std::time::Instant::now();
        let mut sim = Simulation::new(setup.clone()).unwrap();
        let mut out = Vec::new();
        for frame in [1, SECOND / 2, SECOND, 2 * SECOND, frames] {
            sim.advance_to(frame, &AtomicBool::new(false), |_| {})
                .unwrap();
            out.push((frame, cloth(&sim, frame).positions));
        }
        println!("{name}: {:.1} s", started.elapsed().as_secs_f32());
        let lines = &setup.cloths[0].lines;
        let json = serde_json::json!({ "frames": out, "lines": lines });
        std::fs::write(format!("{dir}/{name}.json"), json.to_string()).unwrap();
    }
}

#[test]
fn children_follow_their_guides() {
    // Every fourth strand of hair leaning down is a guide. The guides
    // sag; the children move with them and stay off the head.
    let mut setup = hair(80, 0.8);
    let roots: Vec<u32> = (0..80).map(|s| s * 25).collect();
    let c = &mut setup.cloths[0];
    let s = c.strands.as_mut().unwrap();
    s.style_hold = 0.0;
    s.guides = roots.iter().copied().step_by(4).collect();
    let rest = c.points.clone();
    let straight = run(setup.clone(), SECOND);
    let p = cloth(&straight, SECOND).positions;
    let drop = |i: usize| rest[i][1] - p[i][1];
    let guide_drop: f32 = (0..20).map(|g| drop(g * 100 + 24)).sum::<f32>() / 20.0;
    let child_drop: f32 = (0..80)
        .filter(|s| s % 4 != 0)
        .map(|s| drop(s * 25 + 24))
        .sum::<f32>()
        / 60.0;
    println!("tips dropped {guide_drop:.4} m (guides), {child_drop:.4} m (children)");
    assert!(guide_drop > 0.005, "the guides should sag: {guide_drop}");
    assert!(
        (child_drop - guide_drop).abs() < 0.5 * guide_drop,
        "children should sag about as much: {child_drop} against {guide_drop}"
    );
    let inside = (p.iter())
        .filter(|x| length(**x, [0.0, 1.6, 0.0]) < 0.095)
        .count();
    assert!(inside < 25, "{inside} points deep in the head");
    // Resumed from the cache it carries on the same.
    let mut half = Simulation::new(setup.clone()).unwrap();
    half.advance_to(10, &AtomicBool::new(false), |_| {})
        .unwrap();
    let path = scratch("strand-guides").join("g.opsim");
    half.save(&path, 1).unwrap();
    let mut loaded = Simulation::load(&path, 1, setup).unwrap();
    loaded
        .advance_to(SECOND, &AtomicBool::new(false), |_| {})
        .unwrap();
    assert_eq!(cloth(&loaded, SECOND).positions, p);
}
