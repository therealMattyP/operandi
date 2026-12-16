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
