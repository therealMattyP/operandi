//! Random falloff (beyond Modo, after Taz's RandomFalloff kit). Original
//! test data.
use glam::DVec3;
use operandi_core::falloff_random::random_weights;
use operandi_core::*;

fn face(vertices: Vec<u32>, part: Option<&str>) -> Face {
    Face {
        vertices,
        uv: None,
        material: Default::default(),
        smooth: false,
        part: part.map(Into::into),
        material_label: None,
    }
}

/// Two separate quads (points 0-3 and 4-7) plus a third (8-11) that shares
/// the second's Part tag.
fn three_quads() -> Mesh {
    let mut vertices = Vec::new();
    for q in 0..3 {
        let x = q as f64 * 3.;
        for (dx, dz) in [(0., 0.), (0., 1.), (1., 1.), (1., 0.)] {
            vertices.push(DVec3::new(x + dx, 0., dz));
        }
    }
    Mesh {
        vertices,
        faces: vec![
            face(vec![0, 1, 2, 3], Some("A")),
            face(vec![4, 5, 6, 7], Some("B")),
            face(vec![8, 9, 10, 11], Some("B")),
        ]
        .into(),
        ..Default::default()
    }
}

fn polygons(faces: &[u32]) -> Selection {
    Selection {
        mode: Mode::Polygon,
        faces: faces.to_vec().into(),
        ..Default::default()
    }
}

#[test]
fn defaults_follow_the_kit() {
    let f = RandomFalloff::default();
    assert_eq!(
        (f.source, f.seed, f.bipolar),
        (RandomSource::Element, 1074, false)
    );
    assert_eq!(
        RandomSource::from_name("island"),
        Some(RandomSource::Island)
    );
    assert_eq!(
        RandomSource::from_name("Part Tag"),
        Some(RandomSource::Part)
    );
}

#[test]
fn island_and_part_share_one_weight_per_group() {
    let mesh = three_quads();
    let all = polygons(&[]);
    let island = RandomFalloff {
        source: RandomSource::Island,
        ..Default::default()
    };
    let w = random_weights(&mesh, &all, island);
    for q in 0..3 {
        let first = w[q * 4];
        assert!((0. ..1.).contains(&first));
        assert!(w[q * 4..q * 4 + 4].iter().all(|&x| x == first));
    }
    assert_ne!(w[0], w[4]);
    let part = RandomFalloff {
        source: RandomSource::Part,
        ..Default::default()
    };
    let w = random_weights(&mesh, &all, part);
    assert_eq!(w[4], w[8], "same Part tag, same weight");
    assert_ne!(w[0], w[4]);
}

#[test]
fn only_the_selection_draws_weights() {
    let mesh = three_quads();
    let f = RandomFalloff::default();
    let w = random_weights(&mesh, &polygons(&[1]), f);
    assert!(w[..4].iter().chain(&w[8..]).all(|&x| x == 0.));
    assert!(w[4..8].iter().all(|&x| x == w[4]) && w[4] > 0.);
}

#[test]
fn seed_and_bipolar_change_the_draw() {
    let mesh = three_quads();
    let sel = Selection {
        mode: Mode::Vertex,
        ..Default::default()
    };
    let a = random_weights(&mesh, &sel, RandomFalloff::default());
    let again = random_weights(&mesh, &sel, RandomFalloff::default());
    assert_eq!(a, again, "the same seed draws the same weights");
    let b = random_weights(
        &mesh,
        &sel,
        RandomFalloff {
            seed: 7,
            ..Default::default()
        },
    );
    assert_ne!(a, b);
    let bi = random_weights(
        &mesh,
        &sel,
        RandomFalloff {
            bipolar: true,
            ..Default::default()
        },
    );
    assert!(bi.iter().all(|w| (-1. ..1.).contains(w)));
    for (u, b) in a.iter().zip(&bi) {
        assert!((u * 2. - 1. - b).abs() < 1e-12);
    }
}

#[test]
fn command_takes_its_options() {
    let parsed = |line: &str| match command_line::parse_sculpt(line) {
        Some(command_line::SculptLine::Falloff { falloff, .. }) => falloff,
        other => panic!("{line}: {other:?}"),
    };
    assert_eq!(
        parsed("falloff.random source:part seed:3 bipolar:true"),
        Falloff::Random(RandomFalloff {
            source: RandomSource::Part,
            seed: 3,
            bipolar: true,
        })
    );
    assert!(!matches!(
        command_line::parse_sculpt("falloff.random seed:-1"),
        Some(command_line::SculptLine::Falloff { .. })
    ));
}

/// The falloff reaches a deform: Move with a Random falloff moves the
/// selected quad's points by one shared random weight.
#[test]
fn move_reads_the_random_weights() {
    let mut scene = Scene::default();
    scene.new_mesh().unwrap();
    scene.active_mut().unwrap().mesh = three_quads().into();
    let id = scene.selection.item.unwrap();
    scene.selection.mode = Mode::Polygon;
    scene.selection.faces = vec![0].into();
    let stack = ActiveFalloff::new(Falloff::Random(RandomFalloff {
        source: RandomSource::Island,
        ..Default::default()
    }));
    let prepared = stack.prepare(&scene, id).unwrap();
    let w: Vec<f64> = (0..12u32)
        .map(|p| stack.weight_at(DVec3::ZERO, p, prepared.inputs()))
        .collect();
    assert!(w[0] > 0. && w[..4].iter().all(|&x| x == w[0]));
    assert!(w[4..].iter().all(|&x| x == 0.));
}
