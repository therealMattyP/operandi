//! Particle Surface blobs (PHYS-Q52): Point Smoothing and stretched blobs
//! (after Yu and Turk 2013). A lone particle stays a ball of its radius,
//! a one-particle sheet stays thin and flat, a packed block keeps its
//! size, jittered particles give a smoother top, and the result is closed
//! and the same every time; in the scene the settings are one undo step
//! each, a new liquid surface starts with them and a bigger radius, and
//! they save as native version 200.
use glam::{DVec3, dvec3};
use operandi_core::physics_surface::{BlobShape, DEFAULT_STRETCH};
use operandi_core::physics_surface_mesh::{SurfaceMesh, SurfaceParams, mesh_particles};
use operandi_core::*;
use serde_json::Value;

fn params(radius: f64) -> SurfaceParams {
    SurfaceParams {
        radius,
        voxel_size: radius * 0.25,
        reach: 2.0,
        smoothing: 0,
        point_smoothing: 0.0,
        stretch: None,
    }
}

fn stretched(radius: f64) -> SurfaceParams {
    SurfaceParams {
        point_smoothing: 0.9,
        stretch: Some(DEFAULT_STRETCH),
        ..params(radius)
    }
}

/// Every edge has two quads running opposite ways.
fn assert_closed(m: &SurfaceMesh) {
    let mut edges = std::collections::HashMap::<(u32, u32), i32>::new();
    for q in &m.quads {
        for j in 0..4 {
            *edges.entry((q[j], q[(j + 1) % 4])).or_default() += 1;
        }
    }
    for (&(a, b), &n) in &edges {
        assert_eq!(n, 1, "edge {a}-{b} is used {n} times one way");
        assert_eq!(edges.get(&(b, a)), Some(&1), "edge {a}-{b} is open");
    }
}

fn volume(m: &SurfaceMesh) -> f64 {
    let mut v = 0.0;
    for q in &m.quads {
        let p = q.map(|i| m.points[i as usize]);
        v += p[0].dot(p[1].cross(p[2])) + p[0].dot(p[2].cross(p[3]));
    }
    v / 6.0
}

/// A small, fixed jitter in -1..1 per index and axis.
fn jitter(i: usize, axis: usize) -> f64 {
    let t = (i * 3 + axis) as f64 * 12.9898;
    (t.sin() * 43758.5453).fract() * 2.0 - 1.0
}

/// A sheet `layers` particles thick in the XZ plane, `n`×`n`, `gap`
/// apart, each particle knocked up or down by up to `wobble` × gap, as the
/// particles of a thin splash sheet lie.
fn sheet(n: usize, layers: usize, gap: f64, wobble: f64) -> Vec<DVec3> {
    (0..n * n * layers)
        .map(|k| {
            let (i, layer) = (k % (n * n), k / (n * n));
            let y = layer as f64 + jitter(k, 1) * wobble;
            dvec3((i % n) as f64, y, (i / n) as f64) * gap
        })
        .collect()
}

/// The highest surface point in each column of `cell`-wide squares over
/// the XZ square from `lo` to `hi`: the top as a height field.
fn top_heights(m: &SurfaceMesh, (lo, hi): (f64, f64), cell: f64) -> Vec<f64> {
    let mut tops = std::collections::BTreeMap::<(i64, i64), f64>::new();
    for q in &m.points {
        if (lo..hi).contains(&q.x) && (lo..hi).contains(&q.z) {
            let key = ((q.x / cell).floor() as i64, (q.z / cell).floor() as i64);
            let top = tops.entry(key).or_insert(f64::MIN);
            *top = top.max(q.y);
        }
    }
    tops.into_values().collect()
}

/// Standard deviation.
fn wobble(v: &[f64]) -> f64 {
    let mean = v.iter().sum::<f64>() / v.len() as f64;
    (v.iter().map(|y| (y - mean).powi(2)).sum::<f64>() / v.len() as f64).sqrt()
}

/// The Y of the surface points over the middle of the XZ square of side
/// `side` (a margin of a quarter kept off the edges), above or below
/// `split`.
fn middle_heights(m: &SurfaceMesh, side: f64, split: f64, above: bool) -> Vec<f64> {
    let inside = side * 0.25..side * 0.75;
    (m.points.iter())
        .filter(|q| inside.contains(&q.x) && inside.contains(&q.z))
        .filter(|q| (q.y > split) == above)
        .map(|q| q.y)
        .collect()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

#[test]
fn a_lone_particle_stays_a_ball_of_its_radius() {
    let at = dvec3(0.31, -1.2, 4.07);
    let m = mesh_particles(&[at], &[], &stretched(0.1)).unwrap();
    assert_closed(&m);
    let mean = m.points.iter().map(|p| (*p - at).length()).sum::<f64>() / m.points.len() as f64;
    assert!((mean - 0.1).abs() < 0.01, "mean radius {mean}");
    let ball = 4.0 / 3.0 * std::f64::consts::PI * 0.001;
    assert!(
        (volume(&m) / ball - 1.0).abs() < 0.15,
        "volume {}",
        volume(&m)
    );
}

#[test]
fn stretched_blobs_keep_a_one_particle_sheet_thin_and_flat() {
    // Particles 0.8 radius apart in one wobbly layer: round blobs make a
    // sheet a full particle diameter thick that follows every wobble.
    let r = 0.05;
    let gap = 0.8 * r;
    let n = 16;
    let side = (n - 1) as f64 * gap;
    let pts = sheet(n, 1, gap, 0.25);
    let middle = mean(&pts.iter().map(|p| p.y).collect::<Vec<_>>());
    let round = mesh_particles(&pts, &[], &params(r)).unwrap();
    let flat = mesh_particles(&pts, &[], &stretched(r)).unwrap();
    assert_closed(&round);
    assert_closed(&flat);
    let faces = |m: &SurfaceMesh| {
        let (top, bottom) = (
            middle_heights(m, side, middle, true),
            middle_heights(m, side, middle, false),
        );
        assert!(top.len() > 20 && bottom.len() > 20);
        (mean(&top), mean(&bottom))
    };
    let ((round_top, round_bottom), (flat_top, flat_bottom)) = (faces(&round), faces(&flat));
    let (thick, thin) = (round_top - round_bottom, flat_top - flat_bottom);
    assert!(
        thin < 0.6 * thick,
        "stretched {thin} thick vs round {thick}"
    );
    let cell = side * 0.5 / 8.0;
    let (bumpy, even) = (
        wobble(&top_heights(&round, (side * 0.25, side * 0.75), cell)),
        wobble(&top_heights(&flat, (side * 0.25, side * 0.75), cell)),
    );
    assert!(
        even < 0.5 * bumpy,
        "stretched wobble {even} vs round {bumpy}"
    );
    assert!(
        ((flat_top + flat_bottom) / 2.0 - middle).abs() < 0.1 * r,
        "the sheet stays centred on its particles: {flat_top} {flat_bottom} {middle}"
    );
}

#[test]
fn a_packed_block_keeps_its_size_when_stretched() {
    // A full pool must not swell: stretched blobs inside a crowd are
    // round, and the surface ones only flatten. Smoothed and flattened,
    // the surface sits closer to the outer particles than round blobs put
    // it (measured: 0.81 of the radius closer), which suits a liquid: its
    // real surface is about a quarter cell past its outer particles, while
    // round blobs put it 0.6 cells past them.
    let (r, gap) = (0.05, 0.04);
    let pts: Vec<DVec3> = (0..12 * 5 * 12)
        .map(|i| dvec3((i % 12) as f64, ((i / 12) % 5) as f64, (i / 60) as f64) * gap)
        .collect();
    let round = mesh_particles(&pts, &[], &params(r)).unwrap();
    let flat = mesh_particles(&pts, &[], &stretched(r)).unwrap();
    assert_closed(&flat);
    let bounds = |m: &SurfaceMesh| {
        (m.points.iter()).fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        })
    };
    let ((rlo, rhi), (lo, hi)) = (bounds(&round), bounds(&flat));
    for a in 0..3 {
        assert!(
            lo[a] > rlo[a] - 0.05 * r && hi[a] < rhi[a] + 0.05 * r,
            "no bigger"
        );
        assert!(
            lo[a] < rlo[a] + 0.9 * r && hi[a] > rhi[a] - 0.9 * r,
            "not much smaller"
        );
    }
}

#[test]
fn point_smoothing_evens_out_jittered_particles() {
    // A sheet two particles thick with every particle knocked up or down
    // by up to a quarter of the gap, as a splashing liquid leaves them:
    // round blobs follow every particle.
    let r = 0.05;
    let gap = 0.8 * r;
    let n = 16;
    let side = (n - 1) as f64 * gap;
    let pts = sheet(n, 2, gap, 0.25);
    let rough = params(r);
    let smooth = SurfaceParams {
        point_smoothing: 0.9,
        ..rough
    };
    let top = |p: &SurfaceParams| {
        let m = mesh_particles(&pts, &[], p).unwrap();
        assert_closed(&m);
        let tops = top_heights(&m, (side * 0.25, side * 0.75), gap);
        assert!(tops.len() > 40);
        wobble(&tops)
    };
    let (before, after) = (top(&rough), top(&smooth));
    assert!(
        after < 0.5 * before,
        "smoothed top wobble {after} vs {before}"
    );
}

#[test]
fn stretched_surfaces_are_the_same_every_time_and_bad_settings_are_refused() {
    let pts: Vec<DVec3> = (0..300)
        .map(|i| {
            let t = i as f64 * 0.37;
            dvec3(t.sin(), (t * 1.3).cos(), (t * 0.7).sin()) * 0.3
        })
        .collect();
    let p = SurfaceParams {
        smoothing: 2,
        ..stretched(0.05)
    };
    let a = mesh_particles(&pts, &[], &p).unwrap();
    assert_eq!(a, mesh_particles(&pts, &[], &p).unwrap());
    assert_closed(&a);
    for bad in [
        SurfaceParams {
            point_smoothing: 1.5,
            ..params(0.1)
        },
        SurfaceParams {
            point_smoothing: -0.1,
            ..params(0.1)
        },
        SurfaceParams {
            stretch: Some(0.5),
            ..params(0.1)
        },
    ] {
        assert!(mesh_particles(&[DVec3::ZERO], &[], &bad).is_err());
    }
}

// ------------------------------------------------------------ in the scene

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn err(e: &mut Editor, text: &str) -> String {
    command_line::run_line(e, text)
        .expect("headless")
        .expect_err("should be refused")
}

/// A mesh item with a 0.4 m cube's points, and a surface wrapping it.
fn block_and_surface(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    let block = item.id;
    ok(e, &format!("operandi.physics.surface.add item:{block}"));
    e.scene.particle_surfaces().next().unwrap().id
}

fn surface(e: &Editor, id: u64) -> &physics_surface::ParticleSurface {
    e.scene.item(id).unwrap().particle_surface().unwrap()
}

#[test]
fn blob_settings_are_set_one_undo_step_each_and_refused_out_of_range() {
    let mut e = Editor::default();
    let s = block_and_surface(&mut e);
    let before = surface(&e, s).clone();
    assert_eq!(
        before.point_smoothing, 0.0,
        "a mesh's points keep their grain"
    );
    assert_eq!(before.blob_shape, BlobShape::Round);
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{s} attr:pointSmoothing value:0.7"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{s} attr:blobShape value:stretched"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{s} attr:stretch value:6"),
    );
    let now = surface(&e, s);
    assert_eq!(
        (now.point_smoothing, now.blob_shape, now.stretch),
        (0.7, BlobShape::Stretched, 6.0)
    );
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert_eq!(surface(&e, s), &before);
    for bad in [
        "attr:pointSmoothing value:1.2",
        "attr:stretch value:0.9",
        "attr:stretch value:9",
        "attr:blobShape value:square",
    ] {
        err(
            &mut e,
            &format!("operandi.physics.surface.set item:{s} {bad}"),
        );
    }
    assert_eq!(surface(&e, s), &before);
}

#[cfg(feature = "physics")]
#[test]
fn a_new_liquid_surface_starts_smoothed_and_stretched() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.mesh = cube_geometry(DVec3::ZERO, DVec3::splat(0.4))
        .unwrap()
        .into();
    let liquid = item.id;
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{liquid} type:liquid"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.surface.add item:{liquid}"),
    );
    let s = e.scene.particle_surfaces().next().unwrap().id;
    let settings = surface(&e, s);
    assert_eq!(
        settings.point_smoothing,
        physics_surface::LIQUID_POINT_SMOOTHING
    );
    assert_eq!(settings.blob_shape, BlobShape::Stretched);
    // A bigger radius than sand's closes a free surface's pits.
    let resolution = e
        .scene
        .item(liquid)
        .unwrap()
        .continuum()
        .unwrap()
        .resolution;
    assert!(
        (settings.radius - resolution * physics_surface::LIQUID_RADIUS_PER_RESOLUTION).abs()
            < 1e-12
    );
    // A liquid's uneven free surface needs a bigger radius than grains to close its pits.
    const {
        assert!(
            physics_surface::LIQUID_RADIUS_PER_RESOLUTION > physics_surface::RADIUS_PER_RESOLUTION
        )
    };
}

#[test]
fn blob_settings_save_as_version_200_and_older_files_refuse_them() {
    let mut e = Editor::default();
    let s = block_and_surface(&mut e);
    let plain: Value = serde_json::from_slice(&persistence::encode(&e.scene).unwrap()).unwrap();
    assert!(
        plain["version"].as_u64().unwrap() < 200,
        "round blobs, older number"
    );
    ok(
        &mut e,
        &format!("operandi.physics.surface.set item:{s} attr:blobShape value:stretched"),
    );
    let bytes = persistence::encode(&e.scene).unwrap();
    let mut doc: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(doc["version"], 200);
    let back = persistence::decode(&bytes).unwrap();
    assert_eq!(
        back.item(s).unwrap().particle_surface(),
        Some(surface(&e, s))
    );
    doc["version"] = 194.into();
    let older = serde_json::to_vec(&doc).unwrap();
    assert!(persistence::decode(&older).unwrap_err().contains("200"));
}
