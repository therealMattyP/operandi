use super::*;

const MAP: &str = "Texture";

// UVT-343 uses the seam and joined strips from the acceptance fixtures.
// Both quads share mesh edge (1, 4), with the second UV island offset by 0.1.
fn strip(joined: bool) -> Operandi {
    let mut app = Operandi::empty();
    app.run(Command::NewMesh);
    let mut mesh = operandi_core::Mesh {
        vertices: (0..6)
            .map(|i| DVec3::new(f64::from(i % 3), f64::from(i / 3), 0.))
            .collect(),
        faces: vec![
            crate::tests::face(vec![0, 1, 4, 3]),
            crate::tests::face(vec![1, 2, 5, 4]),
        ]
        .into(),
        ..Default::default()
    };
    let (left, right) = if joined { (0.4, 0.8) } else { (0.5, 0.9) };
    mesh.uv_maps.insert(
        MAP.into(),
        [
            [(0., 0.), (0.4, 0.), (0.4, 0.4), (0., 0.4)],
            [(left, 0.), (right, 0.), (right, 0.4), (left, 0.4)],
        ]
        .map(|quad| {
            quad.into_iter()
                .map(|(u, v)| Some(DVec2::new(u, v)))
                .collect()
        })
        .to_vec(),
    );
    app.editor.scene.active_mut().unwrap().mesh = mesh.into();
    app
}

fn marks(app: &Operandi, uv: &UvView) -> Vec<(UvMark, bool)> {
    let map = app.uv_view_map(uv).unwrap();
    let data = uv_cache::uv_data(app.editor.scene.active().unwrap(), &map);
    let sel = &app.editor.scene.selection;
    let mut marks = Vec::new();
    uv_partners::selection_marks(
        &data.geometry,
        data.point_copies(),
        sel,
        sel.uv_edge_picks(&map).map(std::sync::Arc::as_ref),
        |mark, partner| marks.push((mark, partner)),
    );
    marks
}

#[test]
fn move_and_sew_respects_the_picked_uv_edge_side() {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let uv = UvView::default();
    for (picked, target, connect) in [
        (0.4, 0.4, "selected"),
        (0.5, 0.5, "selected"),
        (0.4, 0.5, "unselected"),
        (0.5, 0.4, "unselected"),
        (0.5, 0.45, "average"),
    ] {
        let mut app = strip(false);
        app.run(Command::Mode(Mode::Edge));
        let click = uv.to_screen(rect, DVec2::new(picked, 0.2));
        app.uv_view_click(rect, &uv, click, egui::Modifiers::NONE);
        assert_eq!(app.editor.scene.selection.edges.as_slice(), &[(1, 4)]);

        app.execute(&format!("operandi.uv.moveSew connect:{connect}"));
        let rows = &app.editor.scene.active().unwrap().mesh.uv_maps[MAP];
        for (face, corner, expected_u) in [
            (0, 1, target),
            (1, 0, target),
            (0, 0, target - 0.4),
            (1, 1, target + 0.4),
        ] {
            let u = rows[face][corner].unwrap().x;
            assert!(
                (u - expected_u).abs() < 1e-9,
                "picked {picked}, Connect To {connect}, face {face} corner {corner}: {u} != {expected_u}"
            );
        }
    }
}

#[test]
fn move_and_sew_keeps_the_destination_island_fixed() {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let uv = UvView::default();
    for (picked, target, args) in [
        (0.4, 0, "connect:selected"),
        (0.5, 1, "connect:selected"),
        (0.4, 0, "connect:selected scale:false"),
        (0.4, 1, "connect:unselected scale:false"),
    ] {
        let mut app = strip(false);
        // Different seam lengths leave a gap after fitting without scale.
        let mesh = &mut app.editor.scene.active_mut().unwrap().mesh;
        for point in mesh.uv_maps.get_mut(MAP).unwrap()[1].iter_mut().flatten() {
            point.y *= 2.;
        }
        let before = mesh.uv_maps[MAP].clone();
        app.run(Command::Mode(Mode::Edge));
        app.uv_view_click(
            rect,
            &uv,
            uv.to_screen(rect, DVec2::new(picked, 0.2)),
            egui::Modifiers::NONE,
        );
        assert_eq!(app.editor.scene.selection.edges.as_slice(), &[(1, 4)]);

        app.execute(&format!("operandi.uv.moveSew {args}"));
        let after = &app.editor.scene.active().unwrap().mesh.uv_maps[MAP];
        assert_eq!(after[target], before[target], "picked {picked}, {args}");
        assert_eq!(after[0][1], after[1][0], "first seam endpoint");
        assert_eq!(after[0][2], after[1][3], "second seam endpoint");
        assert_ne!(after[1 - target], before[1 - target]);
    }
}

#[test]
fn uv_tear_off_313_move_respects_picked_seam() {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let uv = UvView::default();
    for (joined, picked, moved_corners) in [
        (false, 0.4, vec![(0, 1), (0, 2)]),
        (false, 0.5, vec![(1, 0), (1, 3)]),
        (true, 0.4, vec![(0, 1), (0, 2), (1, 0), (1, 3)]),
    ] {
        let mut app = strip(joined);
        app.run(Command::Mode(Mode::Edge));
        app.uv_view_click(
            rect,
            &uv,
            uv.to_screen(rect, DVec2::new(picked, 0.2)),
            egui::Modifiers::NONE,
        );
        assert_eq!(app.editor.scene.selection.edges.as_slice(), &[(1, 4)]);
        let before = app.editor.scene.active().unwrap().mesh.uv_maps[MAP].clone();
        app.editor.dispatch(Command::Activate(Tool::Move)).unwrap();
        app.editor
            .dispatch(Command::UvToolSpace(Some(None)))
            .unwrap();
        let mut params = app.editor.session.live.as_ref().unwrap().params.clone();
        params.delta.x = 0.25;
        app.editor.dispatch(Command::Preview(params)).unwrap();
        let after = &app.editor.scene.active().unwrap().mesh.uv_maps[MAP];
        for (f, row) in before.iter().enumerate() {
            for (c, original) in row.iter().enumerate() {
                let delta = if moved_corners.contains(&(f, c)) {
                    0.25
                } else {
                    0.
                };
                assert!(
                    (after[f][c].unwrap() - original.unwrap() - DVec2::new(delta, 0.)).length()
                        < 1e-9,
                    "joined={joined}, picked={picked}, face={f}, corner={c}"
                );
            }
        }
        app.editor.dispatch(Command::Cancel).unwrap();
        assert_eq!(app.editor.scene.active().unwrap().mesh.uv_maps[MAP], before);
    }
}

#[test]
fn uv_seam_partners_follow_the_picked_edge_and_point_copy() {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let uv = UvView::default();
    let mut app = strip(false);
    let point = |u| DVec2::new(u, 0.);
    let edge = |u| (point(u), DVec2::new(u, 0.4));

    app.run(Command::Mode(Mode::Edge));
    for u in [0.4, 0.5] {
        let click = uv.to_screen(rect, DVec2::new(u, 0.2));
        app.uv_view_click(rect, &uv, click, egui::Modifiers::NONE);
        assert_eq!(app.editor.scene.selection.edges.as_slice(), &[(1, 4)]);
        assert_eq!(
            marks(&app, &uv),
            [
                (UvMark::Edge(edge(0.4)), u != 0.4),
                (UvMark::Edge(edge(0.5)), u != 0.5)
            ]
        );
    }
    app.run(Command::Mode(Mode::Vertex));
    for u in [0.4, 0.5] {
        app.uv_view_click(
            rect,
            &uv,
            uv.to_screen(rect, point(u)),
            egui::Modifiers::NONE,
        );
        assert_eq!(app.editor.scene.selection.vertices.as_slice(), &[1]);
        assert_eq!(
            marks(&app, &uv),
            [
                (UvMark::Point(point(0.4)), u != 0.4),
                (UvMark::Point(point(0.5)), u != 0.5)
            ]
        );
    }
    app.run(Command::ClearSelection);
    assert!(marks(&app, &uv).is_empty());
    app.run(Command::Undo);
    assert_eq!(
        marks(&app, &uv),
        [
            (UvMark::Point(point(0.4)), true),
            (UvMark::Point(point(0.5)), false)
        ]
    );
    assert_eq!(
        marks(&app, &UvView::default()),
        [
            (UvMark::Point(point(0.4)), true),
            (UvMark::Point(point(0.5)), false)
        ]
    );
    app.run(Command::Redo);
    assert!(marks(&app, &uv).is_empty());

    let mut app = strip(true);
    let uv = UvView::default();
    app.run(Command::Mode(Mode::Edge));
    let click = uv.to_screen(rect, DVec2::new(0.4, 0.2));
    app.uv_view_click(rect, &uv, click, egui::Modifiers::NONE);
    assert_eq!(marks(&app, &uv), [(UvMark::Edge(edge(0.4)), false)]);
    app.run(Command::Mode(Mode::Vertex));
    app.uv_view_click(
        rect,
        &uv,
        uv.to_screen(rect, point(0.4)),
        egui::Modifiers::NONE,
    );
    assert_eq!(marks(&app, &uv), [(UvMark::Point(point(0.4)), false)]);
}

#[test]
fn uv_seam_point_layer_refreshes_when_a_different_copy_is_picked() {
    let mut app = strip(false);
    let uv = UvView::default();
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    app.run(Command::Mode(Mode::Vertex));
    let click = |app: &mut Operandi, u, mods| {
        app.uv_view_click(rect, &uv, uv.to_screen(rect, DVec2::new(u, 0.)), mods);
    };
    let layer = |app: &Operandi| {
        let item = app.editor.scene.active().unwrap();
        let data = uv_cache::uv_data(item, MAP);
        uv_layers::layers(&data, &item.mesh, &uv, &app.editor.scene.selection)
            .pop()
            .unwrap()
    };

    click(&mut app, 0.4, egui::Modifiers::NONE);
    let left = layer(&app);
    assert!(std::sync::Arc::ptr_eq(&left, &layer(&app)));

    click(&mut app, 0.5, egui::Modifiers::NONE);
    let right = layer(&app);
    assert_eq!(app.editor.scene.selection.vertices.as_slice(), &[1]);
    assert!(!std::sync::Arc::ptr_eq(&left, &right));

    click(&mut app, 0.4, egui::Modifiers::SHIFT);
    assert_eq!(
        marks(&app, &uv),
        [
            (UvMark::Point(DVec2::new(0.4, 0.)), false),
            (UvMark::Point(DVec2::new(0.5, 0.)), false)
        ]
    );
}

/// #3181: a lasso around one side of a seam picks that side; around both
/// sides it picks both, also when one side was picked before.
#[test]
fn a_lasso_around_both_sides_of_a_seam_aligns_both_islands() {
    let rect = Rect::from_min_size(Pos2::ZERO, vec2(400., 400.));
    let uv = UvView::default();
    let (add, plain) = (egui::Modifiers::SHIFT, egui::Modifiers::NONE);
    let lasso = |app: &mut Operandi, from: f64, to: f64, mods| {
        let path = [(from, -0.05), (to, 0.45)].map(|(u, v)| uv.to_screen(rect, DVec2::new(u, v)));
        app.lasso_style = lasso::Style::Rectangle;
        app.uv_lasso(rect, &uv, &path, mods);
    };
    let side = |app: &Operandi| {
        let picks = app.editor.scene.selection.uv_edge_picks(MAP);
        picks.and_then(|picks| picks.face((1, 4)))
    };
    for (first, steps, expected) in [
        ((0.45, 0.55), None, Some(1)),
        ((0.35, 0.45), None, Some(0)),
        ((0.35, 0.55), None, None),
        ((0.35, 0.45), Some((0.35, 0.55)), None),
    ] {
        let mut app = strip(false);
        app.run(Command::Mode(Mode::Edge));
        lasso(&mut app, first.0, first.1, plain);
        if let Some((from, to)) = steps {
            lasso(&mut app, from, to, add);
        }
        assert_eq!(app.editor.scene.selection.edges.as_slice(), &[(1, 4)]);
        assert_eq!(side(&app), expected, "{first:?} then {steps:?}");

        let before = app.editor.scene.active().unwrap().mesh.uv_maps[MAP].clone();
        app.run(Command::UvOp(operandi_core::uv_ops::UvOp::NudgeTile {
            du: 1,
            dv: 0,
        }));
        let after = &app.editor.scene.active().unwrap().mesh.uv_maps[MAP];
        for face in 0..2 {
            let moves = expected.is_none_or(|picked| picked == face as u32);
            assert_eq!(after[face] != before[face], moves, "island {face}");
        }
    }
}
