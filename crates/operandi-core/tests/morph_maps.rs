//! Morph maps: making, picking, editing through, drawing, Apply Morph,
//! Set Value and Clear (SPEC-MORPHS v1.1; cases-morphs.json MRF-CASE-xx on
//! the spec's 1 × 1 × 1 cube, points numbered as in the spec).
use glam::DVec3;
use operandi_core::evaluate::Purpose;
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

fn cube_mesh() -> Mesh {
    let faces = [
        [0, 1, 2, 3],
        [4, 7, 6, 5],
        [0, 4, 5, 1],
        [1, 5, 6, 2],
        [2, 6, 7, 3],
        [3, 7, 4, 0],
    ];
    Mesh {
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
    }
}

fn cube() -> Editor {
    let mut e = Editor::default();
    e.dispatch(Command::NewMesh).unwrap();
    e.scene.active_mut().unwrap().mesh = cube_mesh().into();
    e.synchronize_identities().unwrap();
    e.history.undo.clear();
    e
}

fn mesh(e: &Editor) -> &Mesh {
    &e.scene.active().unwrap().mesh
}

fn base_is_cube(e: &Editor) {
    let want: Vec<DVec3> = CUBE.iter().map(|p| DVec3::from_array(*p)).collect();
    assert_eq!(mesh(e).vertices, want, "the base points stay put");
}

/// Morph `name`'s value on every point (`None` = no value).
fn values(e: &Editor, name: &str) -> Vec<Option<DVec3>> {
    let m = mesh(e);
    let map = &m.attributes.relative_morphs[name];
    (0..m.vertices.len() as u32)
        .map(|v| map.get(&v).copied())
        .collect()
}

fn close(a: Option<DVec3>, b: [f64; 3]) -> bool {
    a.is_some_and(|a| a.abs_diff_eq(DVec3::from_array(b), 1e-9))
}

fn new_morph(e: &mut Editor, name: &str, kind: MorphKind) {
    e.dispatch(Command::NewMorph {
        name: name.into(),
        kind,
        init: true,
    })
    .unwrap();
}

fn pick(e: &mut Editor, names: &[&str]) {
    e.dispatch(Command::PickMorphs(
        names.iter().map(|n| n.to_string()).collect(),
    ))
    .unwrap();
}

fn select_points(e: &mut Editor, points: &[u32]) {
    e.dispatch(Command::Mode(Mode::Vertex)).unwrap();
    e.scene.selection.vertices = points.to_vec().into();
}

/// The Move tool on the selected points, by `delta`, dropped.
fn move_points(e: &mut Editor, points: &[u32], delta: [f64; 3]) {
    select_points(e, points);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::from_array(delta);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
}

#[test]
fn case_01_a_new_relative_morph_is_empty_and_takes_a_move() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    assert!(values(&e, "M").iter().all(Option::is_none), "MRF-11");
    pick(&mut e, &["M"]);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    base_is_cube(&e);
    let m = values(&e, "M");
    assert!(close(m[6], [0., 0.25, 0.]));
    assert!(
        m.iter().enumerate().all(|(v, x)| v == 6 || x.is_none()),
        "MRF-14"
    );
}

#[test]
fn case_02_two_moves_add_up() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    move_points(&mut e, &[6], [0.1, 0., 0.]);
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0.1, 0.25, 0.]));
}

#[test]
fn case_03_moving_back_stores_a_zero() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    move_points(&mut e, &[6], [0., -0.25, 0.]);
    assert!(close(values(&e, "M")[6], [0., 0., 0.]), "MRF-03: kept");
}

#[test]
fn case_04_base_edits_leave_relative_offsets_alone() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    pick(&mut e, &[]);
    move_points(&mut e, &[6], [1., 0., 0.]);
    assert_eq!(mesh(&e).vertices[6], DVec3::new(1.5, 0.5, 0.5));
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]), "MRF-16");
}

#[test]
fn case_05_absolute_morph_starts_at_the_points_and_stores_positions() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    for (v, p) in values(&e, "A").into_iter().enumerate() {
        assert!(close(p, CUBE[v]), "MRF-11: point {v}");
    }
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    base_is_cube(&e);
    assert!(close(values(&e, "A")[6], [0.5, 0.75, 0.5]));
    pick(&mut e, &[]);
    move_points(&mut e, &[6], [1., 0., 0.]);
    assert_eq!(mesh(&e).vertices[6], DVec3::new(1.5, 0.5, 0.5));
    assert!(close(values(&e, "A")[6], [0.5, 0.75, 0.5]), "MRF-16");
}

#[test]
fn case_11_tools_work_on_the_morphed_points() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    select_points(&mut e, &[6, 7]);
    e.dispatch(Command::Activate(Tool::Scale)).unwrap();
    e.dispatch(Command::SetActionCenter(DVec3::ZERO)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    // The Scale tool reads its factors from `delta`.
    p.delta = DVec3::new(1., 2., 1.);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    base_is_cube(&e);
    let m = values(&e, "M");
    assert!(close(m[6], [0., 1., 0.]), "{:?}", m[6]);
    assert!(close(m[7], [0., 0.5, 0.]), "{:?}", m[7]);
}

#[test]
fn case_12_13_edits_go_to_the_first_picked_morph() {
    for (order, edited, other) in [(["M", "N"], "M", "N"), (["N", "M"], "N", "M")] {
        let mut e = cube();
        new_morph(&mut e, "M", MorphKind::Relative);
        new_morph(&mut e, "N", MorphKind::Relative);
        pick(&mut e, &order);
        move_points(&mut e, &[6], [0., 0.25, 0.]);
        assert!(close(values(&e, edited)[6], [0., 0.25, 0.]));
        assert!(values(&e, other).iter().all(Option::is_none));
    }
}

#[test]
fn undo_takes_the_morph_edit_back_and_redo_restores_it() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    e.dispatch(Command::Undo).unwrap();
    base_is_cube(&e);
    assert!(values(&e, "M")[6].is_none());
    e.dispatch(Command::Redo).unwrap();
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]));
}

#[test]
fn cancel_leaves_the_morph_as_it_was() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    select_points(&mut e, &[6]);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::Y;
    e.dispatch(Command::Preview(p)).unwrap();
    assert!(
        close(values(&e, "M")[6], [0., 1., 0.]),
        "the preview writes the morph"
    );
    base_is_cube(&e);
    e.dispatch(Command::Cancel).unwrap();
    assert!(values(&e, "M")[6].is_none());
}

#[test]
fn views_and_picking_show_the_picked_morph_and_renders_the_base() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    let shown = |e: &Editor, purpose| e.evaluated(purpose).active().unwrap().mesh.vertices[6];
    let morphed = DVec3::new(0.5, 0.75, 0.5);
    assert_eq!(shown(&e, Purpose::Pick), morphed);
    assert_eq!(shown(&e, Purpose::Display { base_edit: None }), morphed);
    assert_eq!(
        shown(&e, Purpose::Final),
        DVec3::splat(0.5),
        "renders read the base"
    );
    pick(&mut e, &[]);
    assert_eq!(shown(&e, Purpose::Pick), DVec3::splat(0.5), "MRF-22");
}

#[test]
fn case_06_apply_morph_into_the_base() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    pick(&mut e, &[]);
    e.dispatch(Command::ApplyMorph {
        source: "M".into(),
        amount: 0.5,
    })
    .unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(0.5, 0.625, 0.5));
    assert!(
        close(values(&e, "M")[6], [0., 0.25, 0.]),
        "source unchanged"
    );
}

#[test]
fn case_07_apply_morph_into_the_picked_relative_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    new_morph(&mut e, "T", MorphKind::Relative);
    move_points(&mut e, &[5], [0., 0., 0.5]);
    e.dispatch(Command::ApplyMorph {
        source: "M".into(),
        amount: 2.,
    })
    .unwrap();
    base_is_cube(&e);
    let t = values(&e, "T");
    assert!(close(t[5], [0., 0., 0.5]));
    assert!(close(t[6], [0., 0.5, 0.]));
}

#[test]
fn case_15_apply_absolute_morph_into_the_base() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    pick(&mut e, &[]);
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.5,
    })
    .unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(0.5, 0.75, 0.5));
    assert_eq!(mesh(&e).vertices[5], DVec3::from_array(CUBE[5]));
    assert!(close(values(&e, "A")[6], [0.5, 1., 0.5]));
}

#[test]
fn case_16_apply_relative_morph_into_the_picked_absolute_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    new_morph(&mut e, "A", MorphKind::Absolute);
    e.dispatch(Command::ApplyMorph {
        source: "M".into(),
        amount: 1.,
    })
    .unwrap();
    assert!(close(values(&e, "A")[6], [0.5, 0.75, 0.5]));
    assert!(close(values(&e, "A")[5], CUBE[5]));
}

#[test]
fn case_51_absolute_into_the_picked_relative_morph_adds_the_moves() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    new_morph(&mut e, "M", MorphKind::Relative);
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.5,
    })
    .unwrap();
    let m = values(&e, "M");
    assert!(close(m[6], [0., 0.25, 0.]), "MRF-D01");
    assert!(m.iter().enumerate().all(|(v, x)| v == 6 || x.is_none()));
    base_is_cube(&e);
}

#[test]
fn case_61_63_absolute_into_the_picked_absolute_morph_moves_toward_it() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    new_morph(&mut e, "T", MorphKind::Absolute);
    move_points(&mut e, &[6, 7], [0.2, 0., 0.]);
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.25,
    })
    .unwrap();
    // MRF-30: T += Amount × (S − T). A new absolute morph here starts
    // filled (Init on), so A's point 7 is its base and T7 moves toward it
    // (CASE-63; CASE-61's source started empty).
    assert!(close(values(&e, "T")[6], [0.65, 0.625, 0.5]));
    assert!(close(values(&e, "T")[7], [-0.35, 0.5, 0.5]), "CASE-63");
    base_is_cube(&e);
}

#[test]
fn case_62_a_picked_point_without_a_value_starts_at_its_base() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.5, 0.]);
    new_morph(&mut e, "T", MorphKind::Absolute);
    let id = e.scene.active().unwrap().id;
    let mut mesh = (*e.scene.item(id).unwrap().mesh).clone();
    mesh.attributes
        .relative_morphs
        .get_mut("T")
        .unwrap()
        .remove(&6);
    e.scene.item_mut(id).unwrap().mesh = mesh.into();
    e.dispatch(Command::ApplyMorph {
        source: "A".into(),
        amount: 0.5,
    })
    .unwrap();
    assert!(close(values(&e, "T")[6], [0.5, 0.75, 0.5]), "MRF-D04");
    base_is_cube(&e);
}

#[test]
fn case_08_and_17_clear_removes_every_value() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    command_exec::run(
        &mut e,
        "operandi.statistics.clear",
        serde_json::json!({"row": "vertices.map:morph:M"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    assert!(
        mesh(&e).attributes.relative_morphs.contains_key("M"),
        "the map stays"
    );
    assert!(values(&e, "M").iter().all(Option::is_none));
    // MRF-31 for weights too.
    e.dispatch(Command::NewWeightMap {
        name: "W".into(),
        value: Some(1.),
    })
    .unwrap();
    command_exec::run(
        &mut e,
        "operandi.statistics.clear",
        serde_json::json!({"row": "vertices.map:weight:W"})
            .as_object()
            .unwrap(),
    )
    .unwrap();
    assert!(mesh(&e).attributes.point_weights["W"].is_empty());
}

#[test]
fn case_18_and_50_set_value() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    select_points(&mut e, &[6, 7]);
    e.dispatch(Command::SetMorphValue {
        axis: 1,
        value: 0.3,
    })
    .unwrap();
    assert!(close(values(&e, "M")[6], [0., 0.3, 0.]));
    assert!(close(values(&e, "M")[7], [0., 0.3, 0.]));
    new_morph(&mut e, "A", MorphKind::Absolute);
    select_points(&mut e, &[6, 7]);
    e.dispatch(Command::SetMorphValue {
        axis: 1,
        value: 0.3,
    })
    .unwrap();
    assert!(close(values(&e, "A")[6], [0.5, 0.3, 0.5]));
    assert!(close(values(&e, "A")[7], [-0.5, 0.3, 0.5]));
    base_is_cube(&e);
}

#[test]
fn script_lines_make_pick_and_apply_morphs() {
    let mut e = cube();
    let run = |e: &mut Editor, name: &str, args: serde_json::Value| {
        command_exec::run(e, name, args.as_object().unwrap())
    };
    run(
        &mut e,
        "vertMap.new",
        serde_json::json!({"name": "M", "type": "morf"}),
    )
    .unwrap();
    run(
        &mut e,
        "vertMap.new",
        serde_json::json!({"name": "A", "type": "spot"}),
    )
    .unwrap();
    assert!(mesh(&e).attributes.absolute_morphs.contains("A"));
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"name": "M", "type": "morf", "mode": "set"}),
    )
    .unwrap();
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"name": "A", "type": "morf", "mode": "add"}),
    )
    .unwrap();
    assert_eq!(e.picked_morphs, ["M", "A"]);
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"name": "M", "type": "morf", "mode": "remove"}),
    )
    .unwrap();
    assert_eq!(e.picked_morphs, ["A"]);
    select_points(&mut e, &[6]);
    run(
        &mut e,
        "operandi.morph.setValue",
        serde_json::json!({"axis": 0, "value": 2}),
    )
    .unwrap();
    assert!(close(values(&e, "A")[6], [2., 0.5, 0.5]));
    run(
        &mut e,
        "select.vertexMap",
        serde_json::json!({"type": "morf"}),
    )
    .unwrap();
    assert!(e.picked_morphs.is_empty());
    run(
        &mut e,
        "operandi.morph.apply",
        serde_json::json!({"source": "A", "amount": 1}),
    )
    .unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(2., 0.5, 0.5));
}

#[test]
fn absolute_morphs_survive_save_and_reopen() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    let bytes = persistence::encode(&e.scene).unwrap();
    let reopened = persistence::decode(&bytes).unwrap();
    let m = &reopened.active().unwrap().mesh;
    assert!(m.attributes.absolute_morphs.contains("A"));
    assert_eq!(
        m.attributes.relative_morphs["A"][&6],
        DVec3::new(0.5, 0.75, 0.5)
    );
}

#[test]
fn mrf_04_a_mesh_can_hold_more_than_64_morphs() {
    let mut e = cube();
    for n in 0..100 {
        new_morph(&mut e, &format!("M{n}"), MorphKind::Relative);
    }
    assert_eq!(mesh(&e).attributes.relative_morphs.len(), 100);
    e.scene.validate().unwrap();
}

#[test]
fn a_sculpt_stroke_writes_the_picked_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    let id = e.scene.active().unwrap().id;
    e.dispatch(Command::SculptStroke(Box::new(SculptEdit {
        label: "Push Stroke".into(),
        items: vec![sculpt::SculptItemEdit {
            item: id,
            points: vec![(6, DVec3::new(0.5, 0.75, 0.5))],
        }],
    })))
    .unwrap();
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]));
}

#[test]
fn case_25_26_a_new_point_goes_into_the_base_with_no_morph_value() {
    for picked in ["M", "A"] {
        let mut e = cube();
        new_morph(&mut e, "M", MorphKind::Relative);
        move_points(&mut e, &[6], [0., 0.25, 0.]);
        new_morph(&mut e, "A", MorphKind::Absolute);
        pick(&mut e, &[picked]);
        e.dispatch(Command::NewVertex(DVec3::new(0., 2., 0.)))
            .unwrap();
        let m = mesh(&e);
        assert_eq!(m.vertices.len(), 9);
        assert_eq!(m.vertices[8], DVec3::new(0., 2., 0.), "MRF-17: in the base");
        assert!(
            values(&e, "M")[8].is_none() && values(&e, "A")[8].is_none(),
            "MRF-43"
        );
        assert!(close(values(&e, "M")[6], [0., 0.25, 0.]));
    }
}

// ---- Mirror (MRF-34) ----

/// Morph `name` (made if missing) holding exactly `values`.
fn set_values(e: &mut Editor, name: &str, kind: MorphKind, values: &[(u32, [f64; 3])]) {
    if !mesh(e).attributes.relative_morphs.contains_key(name) {
        new_morph(e, name, kind);
    }
    let id = e.scene.active().unwrap().id;
    let mut m = mesh(e).clone();
    let map = m.attributes.relative_morphs.get_mut(name).unwrap();
    if kind == MorphKind::Relative {
        map.clear();
    }
    for &(v, p) in values {
        map.insert(v, DVec3::from_array(p));
    }
    e.scene.item_mut(id).unwrap().mesh = m.into();
}

fn mirror(e: &mut Editor, symmetry: Symmetry, selected: &[u32], source: &str, dest: &str) {
    e.symmetry = symmetry;
    select_points(e, selected);
    e.dispatch(Command::MirrorMorph {
        source: source.into(),
        dest: dest.into(),
    })
    .unwrap();
}

fn only(e: &Editor, name: &str, want: &[(usize, [f64; 3])]) {
    let got = values(e, name);
    for (v, x) in got.iter().enumerate() {
        match want.iter().find(|(w, _)| *w == v) {
            Some((_, p)) => assert!(close(*x, *p), "{name} point {v}: {x:?} != {p:?}"),
            None => assert!(x.is_none(), "{name} point {v} should have no value: {x:?}"),
        }
    }
}

#[test]
fn case_30_mirror_into_itself() {
    let mut e = cube();
    set_values(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.25, 0.]), (5, [0.5, 0., 0.])],
    );
    mirror(&mut e, Symmetry::x(), &[], "M", "M");
    let want = [
        (4, [-0.5, 0., 0.]),
        (5, [0.5, 0., 0.]),
        (6, [0., 0.25, 0.]),
        (7, [0., 0.25, 0.]),
    ];
    only(&e, "M", &want);
    base_is_cube(&e);
    e.dispatch(Command::Undo).unwrap();
    only(&e, "M", &[(5, [0.5, 0., 0.]), (6, [0., 0.25, 0.])]);
}

#[test]
fn case_31_mirror_into_a_new_map() {
    let mut e = cube();
    set_values(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.25, 0.]), (5, [0.5, 0., 0.])],
    );
    mirror(&mut e, Symmetry::x(), &[], "M", "Mm");
    only(&e, "M", &[(5, [0.5, 0., 0.]), (6, [0., 0.25, 0.])]);
    only(&e, "Mm", &[(4, [-0.5, 0., 0.]), (7, [0., 0.25, 0.])]);
}

#[test]
fn case_32_mirror_needs_symmetry() {
    let mut e = cube();
    set_values(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.25, 0.]), (5, [0.5, 0., 0.])],
    );
    let before = e.scene.clone();
    let r = e.dispatch(Command::MirrorMorph {
        source: "M".into(),
        dest: "M".into(),
    });
    assert!(r.is_err());
    assert_eq!(e.scene, before);
}

#[test]
fn case_33_both_sides_the_plus_side_wins() {
    let mut e = cube();
    set_values(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(6, [0., 0.25, 0.]), (7, [0., 0., 0.1])],
    );
    mirror(&mut e, Symmetry::x(), &[], "M", "M");
    only(&e, "M", &[(6, [0., 0.25, 0.]), (7, [0., 0.25, 0.])]);
}

#[test]
fn case_52_mirror_into_an_existing_map_keeps_its_other_values() {
    let mut e = cube();
    set_values(&mut e, "M", MorphKind::Relative, &[(6, [0., 0.25, 0.])]);
    set_values(
        &mut e,
        "D",
        MorphKind::Relative,
        &[(0, [0., -0.5, 0.]), (5, [0., 0., 0.3])],
    );
    mirror(&mut e, Symmetry::x(), &[], "M", "D");
    only(&e, "M", &[(6, [0., 0.25, 0.])]);
    only(
        &e,
        "D",
        &[(0, [0., -0.5, 0.]), (5, [0., 0., 0.3]), (7, [0., 0.25, 0.])],
    );
}

#[test]
fn case_53_mirror_across_y() {
    let mut e = cube();
    set_values(&mut e, "M", MorphKind::Relative, &[(6, [0.1, 0.25, 0.])]);
    let y = Symmetry {
        axis: Some(1),
        ..Symmetry::OFF
    };
    mirror(&mut e, y, &[], "M", "M");
    only(&e, "M", &[(2, [0.1, -0.25, 0.]), (6, [0.1, 0.25, 0.])]);
}

#[test]
fn case_54_a_value_on_the_minus_side_only_copies_across() {
    let mut e = cube();
    set_values(&mut e, "M", MorphKind::Relative, &[(7, [0.1, 0.25, 0.])]);
    mirror(&mut e, Symmetry::x(), &[], "M", "M");
    only(&e, "M", &[(6, [-0.1, 0.25, 0.]), (7, [0.1, 0.25, 0.])]);
}

#[test]
fn case_55_nothing_selected_the_plus_point_wins() {
    let mut e = cube();
    set_values(
        &mut e,
        "M",
        MorphKind::Relative,
        &[(4, [0., 0., 0.1]), (5, [0., 0.25, 0.])],
    );
    mirror(&mut e, Symmetry::x(), &[], "M", "M");
    only(&e, "M", &[(4, [0., 0.25, 0.]), (5, [0., 0.25, 0.])]);
}

#[test]
fn case_56_absolute_mirror_reflects_the_position() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    set_values(&mut e, "A", MorphKind::Absolute, &[(6, [0.6, 0.75, 0.5])]);
    mirror(&mut e, Symmetry::x(), &[], "A", "A");
    let mut want: Vec<(usize, [f64; 3])> = CUBE.iter().copied().enumerate().collect();
    want[6].1 = [0.6, 0.75, 0.5];
    want[7].1 = [-0.6, 0.75, 0.5];
    only(&e, "A", &want);
    base_is_cube(&e);
}

#[test]
fn case_60_selected_points_are_the_sources() {
    let start = [(4, [0., 0., 0.1]), (5, [0., 0.25, 0.])];
    for (selected, want) in [
        (vec![5], [(4, [0., 0.25, 0.]), (5, [0., 0.25, 0.])]),
        (vec![4], [(4, [0., 0., 0.1]), (5, [0., 0., 0.1])]),
        (vec![1, 2, 5, 6], [(4, [0., 0.25, 0.]), (5, [0., 0.25, 0.])]),
    ] {
        let mut e = cube();
        set_values(&mut e, "M", MorphKind::Relative, &start);
        mirror(&mut e, Symmetry::x(), &selected, "M", "M");
        only(&e, "M", &want);
    }
}

#[test]
fn mirror_script_line() {
    let mut e = cube();
    set_values(&mut e, "M", MorphKind::Relative, &[(6, [0., 0.25, 0.])]);
    e.symmetry = Symmetry::x();
    select_points(&mut e, &[]);
    let args = serde_json::json!({"source": "M", "dest": "N"});
    command_exec::run(&mut e, "operandi.morph.mirror", args.as_object().unwrap()).unwrap();
    only(&e, "N", &[(7, [0., 0.25, 0.])]);
}

/// Switching the picked morph while a tool is live keeps the work done so
/// far in the morph it was made in, as an undo step of its own.
#[test]
fn switching_the_pick_mid_tool_keeps_the_work_so_far() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Relative);
    new_morph(&mut e, "B", MorphKind::Relative);
    pick(&mut e, &["A"]);
    select_points(&mut e, &[6]);
    e.dispatch(Command::Activate(Tool::Move)).unwrap();
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::new(0., 0.25, 0.);
    e.dispatch(Command::Preview(p)).unwrap();
    let steps = e.history.undo.len();
    pick(&mut e, &["B"]);
    assert_eq!(e.history.undo.len(), steps + 1, "the work so far is a step");
    let mut p = e.session.live.as_ref().unwrap().params.clone();
    p.delta = DVec3::new(0.1, 0., 0.);
    e.dispatch(Command::Preview(p)).unwrap();
    e.dispatch(Command::Drop).unwrap();
    base_is_cube(&e);
    assert!(
        close(values(&e, "A")[6], [0., 0.25, 0.]),
        "{:?}",
        values(&e, "A")[6]
    );
    assert!(
        close(values(&e, "B")[6], [0.1, 0., 0.]),
        "{:?}",
        values(&e, "B")[6]
    );
}

fn set_position_y(e: &mut Editor, value: f64, expected: Option<PositionTarget>) -> Result<()> {
    e.dispatch(Command::SetPosition(PositionAssignment {
        space: PositionSpace::Local,
        axis: PositionAxis::Y,
        value,
        expected,
    }))
}

#[test]
fn mrf_14_set_position_writes_the_picked_relative_morph() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    select_points(&mut e, &[6]);
    let target = e.set_position_target().unwrap();
    set_position_y(&mut e, 1.0, Some(target)).unwrap();
    base_is_cube(&e);
    let m = values(&e, "M");
    assert!(close(m[6], [0., 0.5, 0.]), "{:?}", m[6]);
    assert!(m.iter().enumerate().all(|(v, x)| v == 6 || x.is_none()));
    e.dispatch(Command::Undo).unwrap();
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0., 0.25, 0.]), "undo");
    e.dispatch(Command::Redo).unwrap();
    base_is_cube(&e);
    assert!(close(values(&e, "M")[6], [0., 0.5, 0.]), "redo");
}

#[test]
fn mrf_14_set_position_writes_the_picked_absolute_morph() {
    let mut e = cube();
    new_morph(&mut e, "A", MorphKind::Absolute);
    select_points(&mut e, &[6, 7]);
    set_position_y(&mut e, 2.0, None).unwrap();
    base_is_cube(&e);
    let a = values(&e, "A");
    assert!(close(a[6], [0.5, 2.0, 0.5]));
    assert!(close(a[7], [-0.5, 2.0, 0.5]));
    assert!(close(a[0], [-0.5, -0.5, -0.5]), "others keep their value");
}

#[test]
fn set_position_with_no_morph_picked_still_moves_the_base() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    pick(&mut e, &[]);
    select_points(&mut e, &[6]);
    set_position_y(&mut e, 1.0, None).unwrap();
    assert_eq!(mesh(&e).vertices[6], DVec3::new(0.5, 1.0, 0.5));
    assert!(values(&e, "M").iter().all(Option::is_none));
}

#[test]
fn mrf_14_align_works_on_the_morphed_points() {
    let mut e = cube();
    new_morph(&mut e, "M", MorphKind::Relative);
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    // 7 and 5 set the line (both at height 0.5); 6 sits above it in M.
    select_points(&mut e, &[7, 6, 5]);
    e.dispatch(Command::VertexCommand(VertexCommand::Align {
        axes: [true, true, true],
        uniform: false,
    }))
    .unwrap();
    base_is_cube(&e);
    let m = values(&e, "M");
    let six = DVec3::new(0.5, 0.5, 0.5) + m[6].unwrap();
    assert!((six.y - 0.5).abs() < 1e-9, "6 lands on the line: {m:?}");
    assert!(
        m.iter().enumerate().all(|(v, x)| v == 6 || x.is_none()),
        "{m:?}"
    );
}

#[test]
fn mrf_40_legacy_extrude_copies_morph_values() {
    let mut m = cube_mesh();
    let mut map = std::collections::BTreeMap::new();
    map.insert(6u32, DVec3::new(0., 0.25, 0.));
    m.attributes.relative_morphs.insert("M".into(), map);
    let out = m.cap_edit(1, 0., DVec3::Y * 0.2).unwrap();
    let morph = &out.attributes.relative_morphs["M"];
    assert_eq!(out.vertices.len(), 12);
    let copies: Vec<u32> = (8..12).filter(|v| morph.contains_key(v)).collect();
    assert_eq!(copies.len(), 1, "only the copy of point 6 gets a value");
    assert_eq!(morph[&copies[0]], DVec3::new(0., 0.25, 0.));
    assert_eq!(out.vertices[copies[0] as usize], DVec3::new(0.5, 0.7, 0.5));
    assert_eq!(
        morph[&6],
        DVec3::new(0., 0.25, 0.),
        "the source keeps its value"
    );
}

/// MRF-11: Init off starts an absolute morph with no values; moved points
/// then get theirs, the rest stay with the base.
#[test]
fn an_absolute_morph_with_init_off_starts_empty() {
    let mut e = cube();
    let args = serde_json::json!({"name": "A", "type": "spot", "init": false});
    command_exec::run(&mut e, "vertMap.new", args.as_object().unwrap()).unwrap();
    assert!(mesh(&e).attributes.absolute_morphs.contains("A"));
    assert!(values(&e, "A").iter().all(Option::is_none));
    move_points(&mut e, &[6], [0., 0.25, 0.]);
    base_is_cube(&e);
    let a = values(&e, "A");
    assert!(close(a[6], [0.5, 0.75, 0.5]));
    assert_eq!(a.iter().flatten().count(), 1);
    // The move, the switch to Vertices, then the new map.
    for _ in 0..3 {
        e.dispatch(Command::Undo).unwrap();
    }
    assert!(mesh(&e).attributes.relative_morphs.is_empty());
    e.dispatch(Command::Redo).unwrap();
    assert!(mesh(&e).attributes.absolute_morphs.contains("A"));
    assert!(values(&e, "A").iter().all(Option::is_none));
}
