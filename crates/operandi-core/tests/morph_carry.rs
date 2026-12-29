//! Morph maps through modelling tools (SPEC-MORPHS MRF-40..45): copied
//! points copy values, split points average, deleted points renumber,
//! new free points get nothing, joins keep or average. New points are
//! matched by their base position, since the reference numbers new points
//! its own way.
use glam::DVec3;
use operandi_core::morph_maps::MorphKind;
use operandi_core::*;

const CUBE: [[f64; 3]; 8] = [
    [-0.5, -0.5, -0.5],
    [0.5, -0.5, -0.5],
    [0.5, -0.5, 0.5],
    [-0.5, -0.5, 0.5],
    [-0.5, 0.5, -0.5],
    [0.5, 0.5, -0.5],
    [0.5, 0.5, 0.5],
    [-0.5, 0.5, 0.5],
];
const TOP: u32 = 1;

fn cube() -> Editor {
    let faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    let mesh = Mesh {
        vertices: CUBE.iter().map(|p| DVec3::from_array(*p)).collect(),
        faces: faces
            .iter()
            .map(|f| Face {
                vertices: f.to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = mesh.into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

/// Morph `name` of `kind` holding exactly `values` (an absolute one is
/// filled with the base first, as Init on).
fn morph(e: &mut Editor, name: &str, kind: MorphKind, values: &[(u32, [f64; 3])]) {
    let id = e.scene.active().unwrap().id;
    let mut m = mesh(e).clone();
    morph_maps::new_morph(&mut m, name, kind, true).unwrap();
    let map = m.attributes.relative_morphs.get_mut(name).unwrap();
    for &(v, p) in values {
        map.insert(v, DVec3::from_array(p));
    }
    e.scene.item_mut(id).unwrap().mesh = m.into();
}

/// The usual setup: relative M (6 = (0,0.25,0), 5 = (0,0,0.5)) and
/// absolute A (base, 6 = (0.5,0.75,0.5)); nothing picked.
fn setup() -> Editor {
    let mut e = cube();
    morph(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.25, 0.]), (5, [0., 0., 0.5])],
    );
    morph(&mut e, "A", MorphKind::Absolute, &[(6, [0.5, 0.75, 0.5])]);
    e
}

/// Expected: every point by base position, with its value or none.
fn expect(e: &Editor, name: &str, want: &[([f64; 3], Option<[f64; 3]>)]) {
    let m = mesh(e);
    assert_eq!(m.vertices.len(), want.len(), "point count");
    let map = &m.attributes.relative_morphs[name];
    for (base, value) in want {
        let base = DVec3::from_array(*base);
        let v = (m.vertices.iter())
            .position(|p| p.abs_diff_eq(base, 1e-9))
            .unwrap_or_else(|| panic!("no point at {base:?}")) as u32;
        match (map.get(&v), value) {
            (None, None) => {}
            (Some(got), Some(w)) => assert!(
                got.abs_diff_eq(DVec3::from_array(*w), 1e-9),
                "{name} at {base:?}: {got:?} != {w:?}"
            ),
            (got, w) => panic!("{name} at {base:?}: {got:?} != {w:?}"),
        }
    }
}

fn run(e: &mut Editor, line: &str, args: serde_json::Value) {
    command_exec::run(e, line, args.as_object().unwrap()).unwrap();
}

fn select(e: &mut Editor, mode: Mode, items: &[u32]) {
    e.dispatch(Command::Mode(mode)).unwrap();
    match mode {
        Mode::Vertex => e.scene.selection.vertices = items.to_vec().into(),
        _ => e.scene.selection.faces = items.to_vec().into(),
    }
}

fn subdivide_top(e: &mut Editor) {
    select(e, Mode::Polygon, &[TOP]);
    run(e, "poly.subdivide", serde_json::json!({"type": "flat"}));
}

const SUB_BASES: [[f64; 3]; 5] = [
    [-0.5, 0.5, 0.0],
    [0.0, 0.5, 0.5],
    [0.5, 0.5, 0.0],
    [0.0, 0.5, -0.5],
    [0.0, 0.5, 0.0],
];

fn with_cube(
    extra: &[([f64; 3], Option<[f64; 3]>)],
    cube: [Option<[f64; 3]>; 8],
) -> Vec<([f64; 3], Option<[f64; 3]>)> {
    CUBE.iter()
        .copied()
        .zip(cube)
        .chain(extra.iter().copied())
        .collect()
}

#[test]
fn case_14_subdivide_averages_and_skips_zero() {
    let mut e = cube();
    morph(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.1, 0.]), (7, [0., -0.1, 0.])],
    );
    subdivide_top(&mut e);
    let mut c = [None; 8];
    c[6] = Some([0., 0.1, 0.]);
    c[7] = Some([0., -0.1, 0.]);
    let v = [None, Some([0., 0., 0.]), Some([0., 0.05, 0.]), None, None];
    // (0, 0.5, 0.5) between 6 and 7 averages to zero: not stored.
    let extra: Vec<_> = SUB_BASES.iter().copied().zip(v).collect();
    let mut want = with_cube(&extra, c);
    want[9].1 = None;
    want[8].1 = Some([0., -0.05, 0.]);
    expect(&e, "M", &want);
}

#[test]
fn case_20_subdivide_relative_and_absolute() {
    let mut e = setup();
    subdivide_top(&mut e);
    let mut c = [None; 8];
    c[5] = Some([0., 0., 0.5]);
    c[6] = Some([0., 0.25, 0.]);
    let m_new = [
        None,
        Some([0., 0.125, 0.]),
        Some([0., 0.125, 0.25]),
        Some([0., 0., 0.25]),
        Some([0., 0.0625, 0.125]),
    ];
    let extra: Vec<_> = SUB_BASES.iter().copied().zip(m_new).collect();
    expect(&e, "M", &with_cube(&extra, c));
    let mut a: [Option<[f64; 3]>; 8] = CUBE.map(Some);
    a[6] = Some([0.5, 0.75, 0.5]);
    let a_new = [
        None,
        Some([0., 0.625, 0.5]),
        Some([0.5, 0.625, 0.]),
        None,
        Some([0., 0.5625, 0.]),
    ];
    let extra: Vec<_> = SUB_BASES.iter().copied().zip(a_new).collect();
    expect(&e, "A", &with_cube(&extra, a));
}

#[test]
fn case_21_bevel_copies_values() {
    let mut e = setup();
    select(&mut e, Mode::Polygon, &[TOP]);
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    let p = Parameters {
        inset: 0.1,
        shift: 0.2,
        ..e.session.live.as_ref().unwrap().params.clone()
    };
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let mut c = [None; 8];
    c[5] = Some([0., 0., 0.5]);
    c[6] = Some([0., 0.25, 0.]);
    let ring = [
        ([-0.4, 0.7, -0.4], None),
        ([0.4, 0.7, -0.4], Some([0., 0., 0.5])),
        ([0.4, 0.7, 0.4], Some([0., 0.25, 0.])),
        ([-0.4, 0.7, 0.4], None),
    ];
    expect(&e, "M", &with_cube(&ring, c));
    let mut a: [Option<[f64; 3]>; 8] = CUBE.map(Some);
    a[6] = Some([0.5, 0.75, 0.5]);
    let ring = [
        ([-0.4, 0.7, -0.4], Some([-0.5, 0.5, -0.5])),
        ([0.4, 0.7, -0.4], Some([0.5, 0.5, -0.5])),
        ([0.4, 0.7, 0.4], Some([0.5, 0.75, 0.5])),
        ([-0.4, 0.7, 0.4], Some([-0.5, 0.5, 0.5])),
    ];
    expect(&e, "A", &with_cube(&ring, a));
}

#[test]
fn case_23_delete_renumbers_with_the_values() {
    let mut e = setup();
    select(&mut e, Mode::Vertex, &[0]);
    run(&mut e, "delete", serde_json::json!({}));
    let rest = CUBE[1..].to_vec();
    let m: Vec<_> = (1..8)
        .map(|v| match v {
            5 => Some([0., 0., 0.5]),
            6 => Some([0., 0.25, 0.]),
            _ => None,
        })
        .collect();
    expect(&e, "M", &rest.iter().copied().zip(m).collect::<Vec<_>>());
    let a: Vec<_> = (1..8)
        .map(|v| Some(if v == 6 { [0.5, 0.75, 0.5] } else { CUBE[v] }))
        .collect();
    expect(&e, "A", &rest.iter().copied().zip(a).collect::<Vec<_>>());
}

#[test]
fn case_24_join_with_average() {
    let mut e = setup();
    select(&mut e, Mode::Vertex, &[6, 7]);
    run(&mut e, "vert.join", serde_json::json!({"average": true}));
    let mut want: Vec<_> = CUBE[..6].iter().copied().map(|b| (b, None)).collect();
    want[5].1 = Some([0., 0., 0.5]);
    want.push(([0., 0.5, 0.5], Some([0., 0.125, 0.])));
    expect(&e, "M", &want);
    let mut want: Vec<_> = CUBE[..6].iter().copied().map(|b| (b, Some(b))).collect();
    want.push(([0., 0.5, 0.5], Some([0., 0.625, 0.5])));
    expect(&e, "A", &want);
}

#[test]
fn case_57_absolute_join_missing_counts_as_base() {
    let mut e = cube();
    morph(&mut e, "A", MorphKind::Absolute, &[(6, [0.5, 1., 0.5])]);
    e.dispatch(Command::NewVertex(DVec3::new(0.5, 0.5, 1.5)))
        .unwrap();
    select(&mut e, Mode::Vertex, &[6, 8]);
    run(&mut e, "vert.join", serde_json::json!({"average": true}));
    let mut want: Vec<_> = [0, 1, 2, 3, 4, 5, 7]
        .iter()
        .map(|&v| (CUBE[v], Some(CUBE[v])))
        .collect();
    want.push(([0.5, 0.5, 1.], Some([0.5, 0.75, 1.])));
    expect(&e, "A", &want);
}

#[test]
fn case_58_join_without_average_keeps_the_survivor() {
    let mut e = cube();
    morph(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.25, 0.]), (7, [0., 0., 0.5])],
    );
    select(&mut e, Mode::Vertex, &[6, 7]);
    run(&mut e, "vert.join", serde_json::json!({}));
    let mut want: Vec<_> = [0, 1, 2, 3, 4, 5, 7]
        .iter()
        .map(|&v| (CUBE[v], None))
        .collect();
    want[6].1 = Some([0., 0., 0.5]);
    expect(&e, "M", &want);
}

#[test]
fn case_59_merge_by_distance_averages() {
    let mut e = cube();
    morph(&mut e, "M", MorphKind::Relative, &[(6, [0., 0.25, 0.])]);
    e.dispatch(Command::NewVertex(DVec3::new(0.5, 0.5, 0.5)))
        .unwrap();
    select(&mut e, Mode::Vertex, &[]);
    run(
        &mut e,
        "vert.merge",
        serde_json::json!({"range": "fixed", "dist": 0.001}),
    );
    let mut want: Vec<_> = CUBE.iter().map(|&b| (b, None)).collect();
    want[6].1 = Some([0., 0.125, 0.]);
    expect(&e, "M", &want);
}

#[test]
fn case_64_bevel_with_symmetry_copies_each_sides_own_values() {
    let mut e = cube();
    morph(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0.1, 0.25, 0.]), (7, [0.3, 0., 0.])],
    );
    e.symmetry = Symmetry::x();
    // The +X polygon (1 5 6 2) and the −X one (3 7 4 0).
    select(&mut e, Mode::Polygon, &[3, 5]);
    e.dispatch(Command::Activate(Tool::Bevel)).unwrap();
    let p = Parameters {
        inset: 0.1,
        shift: 0.2,
        ..e.session.live.as_ref().unwrap().params.clone()
    };
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    let mut c = [None; 8];
    c[6] = Some([0.1, 0.25, 0.]);
    c[7] = Some([0.3, 0., 0.]);
    let ring: Vec<_> = [
        [-0.7, -0.4, -0.4],
        [0.7, -0.4, -0.4],
        [0.7, -0.4, 0.4],
        [-0.7, -0.4, 0.4],
        [-0.7, 0.4, -0.4],
        [0.7, 0.4, -0.4],
        [0.7, 0.4, 0.4],
        [-0.7, 0.4, 0.4],
    ]
    .into_iter()
    .map(|b| {
        let v = match b {
            [0.7, 0.4, 0.4] => Some([0.1, 0.25, 0.]),
            [-0.7, 0.4, 0.4] => Some([0.3, 0., 0.]),
            _ => None,
        };
        (b, v)
    })
    .collect();
    expect(&e, "M", &with_cube(&ring, c));
}

#[test]
fn case_65_spike_tip_gets_no_value() {
    let mut e = cube();
    morph(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(5, [0.4, 0., 0.]), (6, [0., 0.25, 0.])],
    );
    morph(&mut e, "F", MorphKind::Absolute, &[]);
    let out = spike_geometry(mesh(&e), &[TOP], 0.5).unwrap().mesh;
    let tip = (out.vertices.len() - 1) as u32;
    assert_eq!(out.vertices.len(), 9);
    for name in ["M", "F"] {
        assert_eq!(
            out.attributes.relative_morphs[name].get(&tip),
            None,
            "{name}"
        );
    }
    assert_eq!(out.attributes.relative_morphs["F"].len(), 8);
    assert_eq!(out.attributes.relative_morphs["M"].len(), 2);
}

#[test]
fn mrf_48_reduction_survivors_keep_their_values() {
    // A square fan around a centre point; the centre goes, corners stay.
    let mut mesh = Mesh {
        vertices: [
            [0., 0., 0.],
            [2., 0., 0.],
            [2., 2., 0.],
            [0., 2., 0.],
            [1., 1., 0.],
        ]
        .map(DVec3::from_array)
        .to_vec(),
        faces: [[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]
            .iter()
            .map(|f| Face {
                vertices: f.to_vec(),
                uv: None,
                material: "Default".into(),
                smooth: true,
                part: None,
                material_label: None,
            })
            .collect::<Vec<_>>()
            .into(),
        ..Default::default()
    };
    morph_maps::new_morph(&mut mesh, "M", MorphKind::Relative, true).unwrap();
    morph_maps::new_morph(&mut mesh, "A", MorphKind::Absolute, true).unwrap();
    let a = &mut mesh.attributes;
    for v in [2u32, 4] {
        a.relative_morphs
            .get_mut("M")
            .unwrap()
            .insert(v, DVec3::splat(v as f64));
    }
    a.relative_morphs
        .get_mut("A")
        .unwrap()
        .insert(3, DVec3::new(0., 3., 1.));
    let params = ReductionParameters::default();
    let out = reduce_polygons(&mesh, &[0, 1, 2, 3], 2, &params)
        .unwrap()
        .mesh;
    for (i, p) in out.vertices.iter().enumerate() {
        let old = mesh.vertices.iter().position(|q| q == p).unwrap() as u32;
        for name in ["M", "A"] {
            let want = mesh.attributes.relative_morphs[name].get(&old);
            assert_eq!(
                out.attributes.relative_morphs[name].get(&(i as u32)),
                want,
                "{name} {i}"
            );
        }
    }
}

#[test]
fn mrf_51_52_symmetrize_copies_mirror_morph_values() {
    // A quad on the +X side with two points on the plane.
    let mut m = Mesh {
        vertices: [[0., 0., 0.], [1., 0., 0.], [1., 1., 0.], [0., 1., 0.]]
            .map(DVec3::from_array)
            .to_vec(),
        faces: vec![Face {
            vertices: vec![0, 1, 2, 3],
            uv: None,
            material: "Default".into(),
            smooth: true,
            part: None,
            material_label: None,
        }]
        .into(),
        ..Default::default()
    };
    morph_maps::new_morph(&mut m, "M", MorphKind::Relative, true).unwrap();
    morph_maps::new_morph(&mut m, "A", MorphKind::Absolute, true).unwrap();
    let a = &mut m.attributes.relative_morphs;
    a.get_mut("M").unwrap().insert(1, DVec3::new(0.1, 0.2, 0.3));
    a.get_mut("M").unwrap().insert(0, DVec3::new(0.5, 0., 0.));
    a.get_mut("A").unwrap().insert(1, DVec3::new(1.2, 0., 0.));
    let (out, _) = Symmetry::x().mirror_append(m, true).unwrap();
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = out.into();
    expect(
        &e,
        "M",
        &[
            ([0., 0., 0.], Some([0.5, 0., 0.])),
            ([1., 0., 0.], Some([0.1, 0.2, 0.3])),
            ([1., 1., 0.], None),
            ([0., 1., 0.], None),
            ([-1., 0., 0.], Some([-0.1, 0.2, 0.3])),
            ([-1., 1., 0.], None),
        ],
    );
    expect(
        &e,
        "A",
        &[
            ([0., 0., 0.], Some([0., 0., 0.])),
            ([1., 0., 0.], Some([1.2, 0., 0.])),
            ([1., 1., 0.], Some([1., 1., 0.])),
            ([0., 1., 0.], Some([0., 1., 0.])),
            ([-1., 0., 0.], Some([-1.2, 0., 0.])),
            ([-1., 1., 0.], Some([-1., 1., 0.])),
        ],
    );
}
