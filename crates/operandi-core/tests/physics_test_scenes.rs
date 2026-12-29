//! Physics test scenes (Leo, 2026-12-20): small original setups that use
//! values, rules and smoke from a simulation together. Each test builds
//! its scene with commands, simulates part of it and checks what should
//! happen. With `OPERANDI_WRITE_PHYSICS_SCENES=<folder>` each scene is
//! also written to `<folder>/<name>.opscene`, to open in the app and
//! simulate there. The scenes are Leo's and stay out of the repository.
#![cfg(feature = "physics")]
use glam::{DVec3, dvec3};
use operandi_core::evaluate::Purpose;
use operandi_core::*;

fn ok(e: &mut Editor, text: &str) {
    if let Err(err) = command_line::run_line(e, text).expect("headless") {
        panic!("{text}: {err}");
    }
}

fn add_box(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let item = e.scene.active_mut().unwrap();
    item.name = name.into();
    item.mesh = cube_geometry(DVec3::ZERO, size).unwrap().into();
    item.transform.translation = at;
    item.id
}

fn collider(e: &mut Editor, name: &str, at: DVec3, size: DVec3) -> u64 {
    let id = add_box(e, name, at, size);
    ok(e, &format!("operandi.physics.makeCollider item:{id}"));
    id
}

fn emitter_set(e: &mut Editor, m: u64, sets: &[&str]) {
    for set in sets {
        ok(
            e,
            &format!("operandi.physics.emitter.set item:{m} attr:{set}"),
        );
    }
}

fn go_to(e: &mut Editor, frame: i64) {
    ok(e, &format!("operandi.physics.simulate frame:{frame}"));
    let t = e.scene.time.rate.tick_of(frame);
    e.set_current_time(t, false).unwrap();
}

/// World-space points item `id` shows now.
fn points(e: &Editor, id: u64) -> Vec<DVec3> {
    let shown = e.evaluated(Purpose::Final);
    let world = shown.world_matrix(id).unwrap();
    (shown.item(id).unwrap().mesh.vertices.iter())
        .map(|p| world.transform_point3(*p))
        .collect()
}

fn position(e: &Editor, id: u64) -> DVec3 {
    let shown = e.evaluated(Purpose::Final);
    shown.world_matrix(id).unwrap().w_axis.truncate()
}

/// Writes the scene at frame 1 into the folder
/// `OPERANDI_WRITE_PHYSICS_SCENES` names, when it names one.
fn keep(e: &mut Editor, name: &str) {
    let Some(dir) = std::env::var_os("OPERANDI_WRITE_PHYSICS_SCENES") else {
        return;
    };
    let t = e.scene.time.rate.tick_of(1);
    e.set_current_time(t, false).unwrap();
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    let bytes = persistence::encode(&e.scene).unwrap();
    std::fs::write(dir.join(format!("{name}.opscene")), bytes).unwrap();
}

fn time_range(e: &mut Editor, last: i64) {
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        e,
        &format!("operandi.physics.solver.set item:{solver} attr:end value:{last}"),
    );
}

/// Sprinkles of three shapes rain onto a slice of toast and stick where
/// they land; the ones that miss roll off onto the plate.
#[test]
fn sprinkles_stick_to_toast() {
    let mut e = Editor::default();
    collider(&mut e, "Plate", dvec3(0., -0.01, 0.), dvec3(1.2, 0.02, 1.2));
    let toast = collider(&mut e, "Toast", dvec3(0., 0.04, 0.), dvec3(0.5, 0.08, 0.4));
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.particles.add type:box position:[0,0.6,0]",
    );
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    emitter_set(
        &mut e,
        m,
        &[
            "size value:[0.3,0,0.25]",
            "rate value:300",
            "end value:24",
            "lifetime value:0",
            "speed value:0",
            "value name:stick value:1",
        ],
    );
    for set in ["radius value:0.008", "bounce value:0.2"] {
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:{set}"),
        );
    }
    // Three sprinkle shapes: a rod, a ball and a flat chip.
    let shapes = [
        add_box(&mut e, "Rod", dvec3(2., 0., 0.), dvec3(0.024, 0.006, 0.006)),
        add_box(&mut e, "Ball", dvec3(2., 0., 0.2), DVec3::splat(0.01)),
        add_box(
            &mut e,
            "Chip",
            dvec3(2., 0., 0.4),
            dvec3(0.014, 0.003, 0.014),
        ),
    ];
    e.scene.select_item(Some(s));
    for id in shapes {
        e.scene.toggle_item(id);
    }
    ok(
        &mut e,
        &format!("operandi.physics.particles.replicate item:{s}"),
    );
    time_range(&mut e, 72);
    keep(&mut e, "sprinkles-on-toast");
    go_to(&mut e, 60);
    let early = points(&e, s);
    go_to(&mut e, 72);
    let late = points(&e, s);
    assert!(late.len() > 100, "{}", late.len());
    let top = 0.08;
    let on_toast: Vec<usize> = (0..early.len())
        .filter(|&i| early[i].x.abs() < 0.24 && early[i].z.abs() < 0.19 && early[i].y > top)
        .collect();
    assert!(on_toast.len() > early.len() / 2, "most land on the toast");
    for &i in &on_toast {
        assert!(
            (late[i] - early[i]).length() < 1e-4,
            "{:?} stays stuck",
            early[i]
        );
        assert!(late[i].y < top + 0.02, "{:?} lies on the toast", late[i]);
    }
    let _ = toast;
}

/// Ice cubes dropped into a glass of water sink in, bob up and float at
/// the surface.
#[test]
#[ignore = "slow: a minute or more in release, run with --ignored"]
fn ice_cubes_float_in_a_glass_of_water() {
    let mut e = Editor::default();
    collider(&mut e, "Table", dvec3(0., -0.05, 0.), dvec3(2., 0.1, 2.));
    // A square glass, 0.3 m inside, with a 2 cm floor and walls.
    collider(
        &mut e,
        "Glass Bottom",
        dvec3(0., 0.01, 0.),
        dvec3(0.34, 0.02, 0.34),
    );
    for (k, (x, z, w, d)) in [
        (0.16, 0., 0.02, 0.34),
        (-0.16, 0., 0.02, 0.34),
        (0., 0.16, 0.34, 0.02),
        (0., -0.16, 0.34, 0.02),
    ]
    .into_iter()
    .enumerate()
    {
        let name = format!("Glass Wall {}", k + 1);
        collider(&mut e, &name, dvec3(x, 0.24, z), dvec3(w, 0.44, d));
    }
    // Water up to 0.17 m; the liquid's domain is the inside of the glass.
    let water = add_box(&mut e, "Water", dvec3(0., 0.095, 0.), dvec3(0.3, 0.15, 0.3));
    ok(
        &mut e,
        &format!("operandi.physics.continuum.make item:{water} type:liquid"),
    );
    for set in [
        "resolution value:0.01",
        "domain value:[-0.2,0.0,-0.2,0.2,0.48,0.2]",
        "cfl value:1",
        "maxSubsteps value:16",
        "narrowBand value:0",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.continuum.set item:{water} attr:{set}"),
        );
    }
    let cubes: Vec<u64> = (0..3)
        .map(|k| {
            let id = add_box(
                &mut e,
                &format!("Ice {}", k + 1),
                dvec3(
                    -0.07 + 0.07 * k as f64,
                    0.27 + 0.04 * k as f64,
                    0.03 * (k as f64 - 1.),
                ),
                DVec3::splat(0.06),
            );
            ok(&mut e, &format!("operandi.physics.makeDynamic item:{id}"));
            ok(
                &mut e,
                &format!("operandi.physics.set item:{id} attr:density value:800"),
            );
            id
        })
        .collect();
    time_range(&mut e, 96);
    keep(&mut e, "ice-in-a-glass");
    go_to(&mut e, 96);
    let w = points(&e, water);
    let top = w.iter().map(|p| p.y).fold(f64::MIN, f64::max);
    let out = (w.iter())
        .filter(|p| p.x.abs() > 0.15 || p.z.abs() > 0.15)
        .count();
    assert_eq!(out, 0, "no water leaves the glass");
    assert!(
        (0.16..0.26).contains(&top),
        "the water holds its level: {top}"
    );
    for id in cubes {
        let y = position(&e, id).y;
        // Afloat, a cube 0.06 m high at 0.8 of water's density has its
        // middle about 0.018 m under the surface (about 0.17 m up).
        assert!((0.13..0.22).contains(&y), "Ice {id} floats: {y}");
    }
}

/// An explosion inside a shattered torus throws its pieces out; dust
/// particles come from where the glue breaks and trail smoke.
#[test]
#[ignore = "slow: a minute or more in release, run with --ignored"]
fn an_explosion_breaks_a_torus_into_smoking_pieces() {
    let mut e = Editor::default();
    collider(&mut e, "Ground", dvec3(0., -0.5, 0.), dvec3(20., 1., 20.));
    e.dispatch(Command::NewMesh).unwrap();
    let torus = e.scene.active().unwrap().id;
    {
        let item = e.scene.active_mut().unwrap();
        item.name = "Torus".into();
        item.mesh = torus_geometry(&TorusParameters {
            ring_radius: 0.6,
            cross_section: 0.2,
            ..TorusParameters::default()
        })
        .unwrap()
        .into();
        item.transform.translation = dvec3(0., 0.25, 0.);
    }
    ok(
        &mut e,
        &format!("operandi.physics.shatter item:{torus} pieces:24 seed:3"),
    );
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.force.add type:radial position:[0,0.2,0]",
    );
    let blast = e
        .scene
        .items
        .iter()
        .find(|i| i.physics_force().is_some())
        .unwrap()
        .id;
    for (frame, strength) in [(9, 0), (10, 400), (12, 0)] {
        ok(
            &mut e,
            &format!(
                "operandi.key.add channel:{blast}:forceStrength frame:{frame} value:{strength}"
            ),
        );
    }
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.particles.add type:breaks position:[0,0.25,0]",
    );
    let dust = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    emitter_set(
        &mut e,
        m,
        &[
            "rate value:20",
            "speed value:3",
            "spread value:90",
            "lifetime value:2",
        ],
    );
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    for set in ["voxelSize value:0.1", "size value:[6,3,6]"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let source = add_box(&mut e, "Dust Smoke", dvec3(0., 0.25, 0.), DVec3::splat(0.1));
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{source}"),
    );
    for set in [
        format!("emitFrom value:{dust}"),
        "radius value:0.08".into(),
        "inherit value:0.5".into(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.sourceSet item:{source} attr:{set}"),
        );
    }
    time_range(&mut e, 48);
    keep(&mut e, "torus-explosion");
    go_to(&mut e, 30);
    let pieces: Vec<u64> = (e.scene.items.iter())
        .filter(|i| i.physics_body().is_some() && i.name.starts_with("Torus"))
        .map(|i| i.id)
        .collect();
    assert!(pieces.len() >= 20, "{}", pieces.len());
    let spread = pieces
        .iter()
        .map(|&p| position(&e, p).length())
        .sum::<f64>()
        / pieces.len() as f64;
    assert!(spread > 1.2, "the pieces fly out: {spread}");
    assert!(!points(&e, dust).is_empty(), "dust where the glue broke");
}

/// A cigarette of sleeping grains burns down from its tip: a rule wakes
/// the grains the glowing tip reaches and they fall as ash, while smoke
/// rises from the tip.
#[test]
#[ignore = "slow: a minute or more in release, run with --ignored"]
fn a_cigarette_burns_down_to_ash() {
    let mut e = Editor::default();
    collider(
        &mut e,
        "Ashtray",
        dvec3(0., -0.01, 0.),
        dvec3(0.6, 0.02, 0.6),
    );
    e.scene.select_item(None);
    ok(
        &mut e,
        "operandi.physics.particles.add type:box position:[0,0.12,0]",
    );
    let s = e.scene.particle_systems().next().unwrap().id;
    let m = e.scene.particle_emitters().next().unwrap().id;
    emitter_set(
        &mut e,
        m,
        &[
            "size value:[0.1,0.006,0.006]",
            "rate value:0",
            "burst value:600",
            "start value:2",
            "end value:2",
            "lifetime value:0",
            "speed value:0",
            "value name:sleep value:1",
        ],
    );
    for set in ["radius value:0.003", "bounce value:0", "friction value:0.9"] {
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:{set}"),
        );
    }
    // The glowing tip runs from the right end to near the left end.
    let tip = add_box(&mut e, "Tip", dvec3(0.1, 0.12, 0.), DVec3::splat(0.012));
    for (frame, x) in [(1, 0.1), (120, -0.07)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{tip}:pos.X frame:{frame} value:{x}"),
        );
    }
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    ok(
        &mut e,
        &format!(
            "operandi.physics.rule.add item:{solver} target:{s} when:\"near(Tip) < 0.012\" set:sleep to:0"
        ),
    );
    ok(&mut e, "operandi.physics.smoke.add position:[0,0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    // 3 mm voxels: a wisp can't be thinner than about three of them.
    for set in ["voxelSize value:0.003", "size value:[0.4,0.6,0.2]"] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let smoke = add_box(
        &mut e,
        "Tip Smoke",
        dvec3(0.1, 0.12, 0.),
        DVec3::splat(0.01),
    );
    for (frame, x) in [(1, 0.1), (120, -0.07)] {
        ok(
            &mut e,
            &format!("operandi.key.add channel:{smoke}:pos.X frame:{frame} value:{x}"),
        );
    }
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{smoke}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.smoke.sourceSet item:{smoke} attr:radius value:0.008"),
    );
    // A mesh source puffs from a shell this thick round it, and a
    // cigarette's smoke is only warm and thick: a thin, slow wisp that
    // curls as it rises (the defaults, 300 K and a 10 cm shell, make a
    // fast column as wide as a hand).
    for set in [
        "thickness value:0.003",
        "temperature value:80",
        "density value:4",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.sourceSet item:{smoke} attr:{set}"),
        );
    }
    time_range(&mut e, 120);
    keep(&mut e, "cigarette");
    go_to(&mut e, 60);
    let pts = points(&e, s);
    assert!(pts.len() > 500);
    let tip_x = position(&e, tip).x;
    let fallen = pts.iter().filter(|p| p.y < 0.1).collect::<Vec<_>>();
    assert!(!fallen.is_empty(), "ash fell");
    assert!(
        fallen.iter().all(|p| p.x > tip_x - 0.03),
        "only burnt grains fell"
    );
    let unburnt = pts
        .iter()
        .filter(|p| p.x < tip_x - 0.03)
        .collect::<Vec<_>>();
    assert!(!unburnt.is_empty());
    assert!(
        unburnt.iter().all(|p| (p.y - 0.12).abs() < 0.01),
        "the rest stays whole"
    );
}

/// Points along each side of the flag.
const FLAG_N: u32 = 13;
/// The flag's width and height, m.
const FLAG_SIZE: f64 = 0.8;

/// A square flag of `FLAG_N` × `FLAG_N` points in the XY plane, its left
/// column at x = 0 and its top row at y = 2, made cloth and pinned along
/// the left column (the pole).
fn flag(e: &mut Editor) -> u64 {
    e.dispatch(Command::NewMesh).unwrap();
    let step = FLAG_SIZE / (FLAG_N - 1) as f64;
    let mut vertices = Vec::new();
    for j in 0..FLAG_N {
        for i in 0..FLAG_N {
            vertices.push(dvec3(i as f64 * step, -(j as f64) * step, 0.));
        }
    }
    let mut faces = Vec::new();
    for j in 0..FLAG_N - 1 {
        for i in 0..FLAG_N - 1 {
            let a = j * FLAG_N + i;
            faces.push(Face {
                vertices: vec![a, a + FLAG_N, a + FLAG_N + 1, a + 1],
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            });
        }
    }
    let item = e.scene.active_mut().unwrap();
    item.name = "Flag".into();
    item.mesh = Mesh {
        vertices,
        faces: faces.into(),
        ..Default::default()
    }
    .into();
    item.transform.translation = dvec3(0., 2., 0.);
    let id = item.id;
    ok(e, &format!("operandi.physics.cloth.make item:{id}"));
    let pole: Vec<String> = (0..FLAG_N).map(|j| (j * FLAG_N).to_string()).collect();
    ok(
        e,
        &format!(
            "operandi.physics.cloth.pin item:{id} points:[{}]",
            pole.join(",")
        ),
    );
    id
}

/// A flag waving on a pole catches fire at its lower edge: a rule counts
/// how long each point has burnt and lights a point once a neighbour has
/// burnt a while (`around`), points that burnt a second are gone
/// (`remove`), and fire comes from the cloth where it burns now (Emit by
/// Value). The flame climbs slowly; the flag is eaten from below.
#[test]
#[ignore = "slow: about a minute in a debug build, run with --ignored"]
fn a_waving_flag_burns_from_below() {
    let mut e = Editor::default();
    add_box(
        &mut e,
        "Pole",
        dvec3(-0.02, 1.0, 0.),
        dvec3(0.03, 2.2, 0.03),
    );
    let flag = flag(&mut e);
    // Wind blows along +X (a Wind force blows along its Y), with gusts.
    e.scene.select_item(None);
    ok(&mut e, "operandi.physics.force.add type:wind");
    let wind = e.scene.active().unwrap().id;
    e.scene.item_mut(wind).unwrap().transform.rotation.z = -std::f64::consts::FRAC_PI_2;
    for set in ["strength value:2", "speed value:4"] {
        ok(
            &mut e,
            &format!("operandi.physics.force.set item:{wind} attr:{set}"),
        );
    }
    e.scene.select_item(None);
    ok(&mut e, "operandi.physics.force.add type:turbulence");
    let gusts = e.scene.active().unwrap().id;
    ok(
        &mut e,
        &format!("operandi.physics.force.set item:{gusts} attr:strength value:3"),
    );
    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    let reach = FLAG_SIZE / (FLAG_N - 1) as f64 * 1.05;
    let bottom = (FLAG_N - 1) * FLAG_N;
    for (set, when, to) in [
        (
            "burn",
            String::new(),
            format!(
                "if(@burn > 0, @burn + dt, if(around(@burn, {reach:.4}) > 0.3 || (frame >= 6 && @id >= {bottom}), 0.001, 0))"
            ),
        ),
        ("fire", String::new(), "@burn > 0 && @burn < 1".into()),
        ("remove", "@burn >= 1".into(), "1".into()),
    ] {
        ok(
            &mut e,
            &format!(
                "operandi.physics.rule.add item:{solver} target:{flag} when:\"{when}\" set:{set} to:\"{to}\""
            ),
        );
    }
    e.scene.select_item(None);
    ok(&mut e, "operandi.physics.smoke.add position:[0.6,1.0,0]");
    let domain = e.scene.smoke_domains().next().unwrap().id;
    for set in [
        "voxelSize value:0.04",
        "size value:[1.4,1.6,0.6]",
        "grow value:off",
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.set item:{domain} attr:{set}"),
        );
    }
    let burner = add_box(&mut e, "Flame", dvec3(0.4, 1.6, 0.), DVec3::splat(0.05));
    ok(
        &mut e,
        &format!("operandi.physics.smoke.source item:{burner} type:fire"),
    );
    for set in [
        format!("emitFrom value:{flag}"),
        "byValue value:fire".into(),
        "thickness value:0.03".into(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.smoke.sourceSet item:{burner} attr:{set}"),
        );
    }
    time_range(&mut e, 120);
    keep(&mut e, "burning-flag");
    let faces = |e: &Editor| {
        e.evaluated(Purpose::Final)
            .item(flag)
            .unwrap()
            .mesh
            .faces
            .clone()
    };
    let all = (FLAG_N - 1) * (FLAG_N - 1);
    go_to(&mut e, 5);
    assert_eq!(
        faces(&e).len(),
        all as usize,
        "nothing burns before frame 6"
    );
    go_to(&mut e, 60);
    let mid = faces(&e);
    assert!(
        mid.len() < all as usize && mid.len() > all as usize / 3,
        "part of it is gone at frame 60: {} of {all}",
        mid.len()
    );
    let top_row = |f: &Face| f.vertices.iter().all(|&v| v < 2 * FLAG_N);
    assert_eq!(
        mid.iter().filter(|f| top_row(f)).count(),
        (FLAG_N - 1) as usize,
        "the top is whole"
    );
    let bottom_row = |f: &Face| f.vertices.iter().any(|&v| v >= bottom);
    assert!(!mid.iter().any(bottom_row), "the bottom is gone");
    let problems = e.physics_problems(solver);
    assert!(problems.is_empty(), "{problems:?}");
    go_to(&mut e, 120);
    let late = faces(&e).len();
    assert!(late < mid.len() / 2, "it keeps burning: {late}");
}

/// How far `p` is from the surface of a torus lying flat around
/// `centre` (ring radius `ring`, tube radius `tube`).
fn off_torus(p: DVec3, centre: DVec3, ring: f64, tube: f64) -> f64 {
    let q = p - centre;
    let across = (q.x * q.x + q.z * q.z).sqrt() - ring;
    ((across * across + q.y * q.y).sqrt() - tube).abs()
}

const TORUS_AT: DVec3 = DVec3::new(0., 1., 0.);
const RING: f64 = 0.6;
const TUBE: f64 = 0.2;
const CUBE_RADIUS: f64 = 0.025;

/// Small cubes come out at three places beside a torus, spread out, push
/// each other apart and stick to its surface: three emitters feed one
/// Particles item that keeps apart, a Surface force pulls the cubes back
/// onto the torus, and a rule gives each stick 1 once it is two seconds
/// old: from then it stays where it touches the torus. Until then the
/// cubes slide over the torus and push each other into one layer, and a
/// cube still lying on others stays free until it reaches the torus.
#[test]
fn cubes_spread_over_a_torus_and_stick() {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    let torus = e.scene.active().unwrap().id;
    {
        let item = e.scene.active_mut().unwrap();
        item.name = "Torus".into();
        item.mesh = torus_geometry(&TorusParameters {
            ring_radius: RING,
            cross_section: TUBE,
            height: TUBE,
            sides: 48,
            segments: 24,
            ..TorusParameters::default()
        })
        .unwrap()
        .into();
        item.transform.translation = TORUS_AT;
    }
    ok(
        &mut e,
        &format!("operandi.physics.makeCollider item:{torus}"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{torus} attr:shape value:mesh"),
    );
    // Three places just outside the ring, a third of a turn apart.
    let r = RING + TUBE + 0.1;
    let places: Vec<DVec3> = (0..3)
        .map(|k| {
            let a = k as f64 * std::f64::consts::TAU / 3.0;
            TORUS_AT + dvec3(r * a.cos(), 0., r * a.sin())
        })
        .collect();
    e.scene.select_item(None);
    let at = |p: DVec3| format!("[{},{},{}]", p.x, p.y, p.z);
    ok(
        &mut e,
        &format!("operandi.physics.particles.add position:{}", at(places[0])),
    );
    let s = e.scene.particle_systems().next().unwrap().id;
    for &p in &places[1..] {
        ok(
            &mut e,
            &format!("operandi.physics.emitter.add position:{} system:{s}", at(p)),
        );
    }
    let emitters: Vec<u64> = e.scene.particle_emitters().map(|m| m.id).collect();
    assert_eq!(emitters.len(), 3);
    for m in emitters {
        emitter_set(
            &mut e,
            m,
            &[
                "rate value:240",
                "end value:12",
                "lifetime value:0",
                "speed value:0.8",
                "spread value:3.14159",
            ],
        );
    }
    for set in [
        format!("radius value:{CUBE_RADIUS}"),
        "drag value:3".into(),
        "bounce value:0".into(),
        "keepApart value:on".into(),
    ] {
        ok(
            &mut e,
            &format!("operandi.physics.particles.set item:{s} attr:{set}"),
        );
    }
    ok(
        &mut e,
        "operandi.physics.solver.set attr:gravity value:[0,0,0]",
    );
    ok(
        &mut e,
        &format!("operandi.physics.rule.add target:{s} when:\"@age > 2\" set:stick to:1"),
    );
    e.scene.select_item(None);
    ok(
        &mut e,
        &format!(
            "operandi.physics.force.add type:surface position:{}",
            at(TORUS_AT)
        ),
    );
    let force = e.scene.active().unwrap().id;
    e.scene.item_mut(force).unwrap().name = "Pull to Torus".into();
    for set in [format!("surface value:{torus}"), "strength value:6".into()] {
        ok(
            &mut e,
            &format!("operandi.physics.force.set item:{force} attr:{set}"),
        );
    }
    // The cubes themselves.
    let cube = add_box(
        &mut e,
        "Cube",
        dvec3(2., 0., 0.),
        DVec3::splat(CUBE_RADIUS * 1.6),
    );
    e.scene.select_item(Some(s));
    e.scene.toggle_item(cube);
    ok(
        &mut e,
        &format!("operandi.physics.particles.replicate item:{s}"),
    );
    time_range(&mut e, 160);
    keep(&mut e, "cubes-on-torus");

    let solver = e.scene.dynamics_solvers().next().unwrap().id;
    go_to(&mut e, 136);
    let settled = points(&e, s);
    let problems = e.physics_problems(solver);
    assert!(problems.is_empty(), "{problems:?}");
    go_to(&mut e, 160);
    let last = points(&e, s);
    assert!(last.len() > 100, "{} cubes", last.len());
    assert_eq!(
        last.len(),
        settled.len(),
        "none made or lost after frame 12"
    );
    for (a, b) in settled.iter().zip(&last) {
        assert!((*a - *b).length() < 1e-4, "{a:?} stays stuck");
    }
    for p in &last {
        let off = off_torus(*p, TORUS_AT, RING, TUBE);
        // One layer: each lies on the torus, none on other cubes.
        assert!(off < 1.5 * CUBE_RADIUS, "{p:?} is {off} m off the torus");
    }
    // They spread: few overlap, and they reach far round the ring from
    // the three places they came out at.
    let close = (0..last.len())
        .filter(|&i| (0..last.len()).any(|j| j != i && last[i].distance(last[j]) < CUBE_RADIUS))
        .count();
    assert!(close * 10 < last.len(), "{close} of {} overlap", last.len());
    let farthest = last
        .iter()
        .map(|p| {
            places
                .iter()
                .map(|q| p.distance(*q))
                .fold(f64::MAX, f64::min)
        })
        .fold(0.0, f64::max);
    assert!(farthest > 0.25, "they spread {farthest} m");
}

/// A ball rolls onto the floor and grows where it touches it: its Mesh
/// Stack selects the polygons on the points that hit something and
/// extrudes them down, after every simulated frame (Reshape Each Frame).
/// The growth lifts it and it keeps going forward.
#[test]
fn a_ball_extrudes_where_it_touches_the_floor() {
    use operandi_core::mesh_stack_editor::{OpRef, SelOpEdit};
    use operandi_core::meshop_selection::{SelKind, SelOp};
    let mut e = Editor::default();
    collider(&mut e, "Floor", dvec3(0.0, -0.1, 0.0), dvec3(8.0, 0.2, 2.0));
    e.dispatch(Command::NewMesh).unwrap();
    let ball = {
        let item = e.scene.active_mut().unwrap();
        item.name = "Ball".into();
        item.mesh = preset::matcap::sphere(16, 8, "Default").unwrap().into();
        item.transform.translation = dvec3(-2.0, 0.55, 0.0);
        item.id
    };
    let base_faces = e.scene.item(ball).unwrap().mesh.faces.len();
    ok(&mut e, &format!("operandi.physics.makeDynamic item:{ball}"));
    ok(
        &mut e,
        &format!("operandi.physics.set item:{ball} attr:velocity value:[2,0,0]"),
    );
    ok(
        &mut e,
        &format!("operandi.physics.set item:{ball} attr:reshape value:on"),
    );
    // Its stack: Polygon Extrude 2 cm down, on the polygons around the
    // points whose `hit` value is 1.
    e.scene.select_item(Some(ball));
    e.dispatch(Command::MeshOpCreate("poly.extrude.item".into()))
        .unwrap();
    let stack = e.scene.item(ball).unwrap().mesh_stack.as_ref().unwrap();
    let op = OpRef {
        item: ball,
        op: stack.ops.last().unwrap().id,
    };
    let values = serde_json::json!({ "shiftY": -0.02 });
    let values = values.as_object().unwrap().clone();
    e.dispatch(Command::MeshOpSet { op, values }).unwrap();
    let row = SelOp::new(SelKind::VertexMapValue {
        map: "hit".into(),
        min: 0.5,
        max: 1.0,
    });
    e.dispatch(Command::MeshOpSelOp {
        op,
        edit: SelOpEdit::Add(row),
    })
    .unwrap();
    time_range(&mut e, 60);
    keep(&mut e, "ball-extrudes-on-the-floor");

    let start = position(&e, ball);
    go_to(&mut e, 60);
    let end = position(&e, ball);
    let shown = e.evaluated(Purpose::Final);
    let faces = shown.item(ball).unwrap().mesh.faces.len();
    // It grew: the shown mesh is the simulated shape, with more polygons.
    assert!(
        faces > base_faces + 8,
        "{faces} polygons, {base_faces} at the start"
    );
    // It kept going forward and stands higher than a plain ball would.
    assert!(end.x - start.x > 0.5, "it went from {start:?} to {end:?}");
    let lowest = points(&e, ball)
        .iter()
        .map(|p| p.y)
        .fold(f64::MAX, f64::min);
    assert!(lowest > -0.05, "it sank to {lowest}");
    let highest = points(&e, ball)
        .iter()
        .map(|p| p.y)
        .fold(f64::MIN, f64::max);
    assert!(
        highest > 1.1,
        "its top is at {highest}, so it didn't grow taller"
    );
}
