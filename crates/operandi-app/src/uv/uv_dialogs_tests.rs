//! UV Unwrap... and Pack UVs... in the app (UV spec v1.1): the Edit tab's UV
//! rows open the dialogs at the remembered values, and OK runs the command
//! as one undo step.
use crate::tests::{draw, pointer};
use crate::*;

/// A 2 x 2 grid of unit quads in XZ, seen from the top.
fn grid_app(ctx: &Context) -> Operandi {
    theme::install(ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let mut mesh = operandi_core::Mesh::default();
    for j in 0..=2u32 {
        for i in 0..=2u32 {
            mesh.vertices.push(DVec3::new(i as f64, 0., j as f64));
        }
    }
    for j in 0..2u32 {
        for i in 0..2u32 {
            let v = j * 3 + i;
            mesh.faces
                .push(crate::tests::face(vec![v, v + 3, v + 4, v + 1]));
        }
    }
    a.editor.scene.active_mut().unwrap().mesh = mesh.into();
    a.camera.view = View::Top;
    a.frame(false);
    a
}

fn click(a: &mut Operandi, ctx: &Context, size: Vec2, at: Pos2) {
    draw(a, ctx, size, vec![Event::PointerMoved(at)]);
    draw(a, ctx, size, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, size, vec![pointer(at, false, Modifiers::NONE)]);
}

/// A press and release in one frame with `mods` held, so two in a row
/// are a double-click.
fn quick_click(a: &mut Operandi, ctx: &Context, size: Vec2, at: Pos2, mods: Modifiers) {
    crate::tests::draw_held(
        a,
        ctx,
        size,
        vec![
            Event::PointerMoved(at),
            pointer(at, true, mods),
            pointer(at, false, mods),
        ],
        mods,
    );
}

#[test]
fn uv_tab_unwrap_and_pack() {
    let ctx = Context::default();
    let size = vec2(1440., 2200.);
    let mut a = grid_app(&ctx);
    a.category = toolbox::Category::Edit;
    draw(&mut a, &ctx, size, vec![]);
    let row = a.form_rects["UV Unwrap"].center();
    click(&mut a, &ctx, size, row);
    let Some(uv_dialogs::UvDialog::Unwrap(form)) = &a.uv_dialog else {
        panic!("UV Unwrap didn't open: {}", a.status);
    };
    // The spec's starting values (UVW-01), from the remembered options.
    let o = uv_dialogs::unwrap_options(
        &form.values,
        a.editor
            .presets
            .get::<operandi_core::uv_tools::UvUnwrapPreset>(),
    );
    assert_eq!(
        o,
        *a.editor
            .presets
            .get::<operandi_core::uv_tools::UvUnwrapPreset>()
    );
    assert_eq!(o.iterations, 100);
    // OK.
    a.uv_dialog = None;
    let steps = a.editor.history.undo.len();
    a.run(Command::UvUnwrap(o));
    let mesh = &a.editor.scene.active().unwrap().mesh;
    assert!(mesh.uv_maps.contains_key("Texture"), "{}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    assert_eq!(a.editor.history.undo.last().unwrap().label, "UV Unwrap");

    let row = a.form_rects["Pack UVs"].center();
    click(&mut a, &ctx, size, row);
    let Some(uv_dialogs::UvDialog::Pack(form)) = &a.uv_dialog else {
        panic!("Pack UVs didn't open: {}", a.status);
    };
    let p = uv_dialogs::pack_options(&form.values);
    assert_eq!(
        p,
        *a.editor
            .presets
            .get::<operandi_core::uv_tools::UvPackPreset>()
    );
    assert!(p.stretch && !p.orient);
    a.uv_dialog = None;
    a.run(Command::PackUvs(p));
    assert_eq!(
        a.editor.history.undo.last().unwrap().label,
        "Pack UVs",
        "{}",
        a.status
    );
}

#[test]
fn typed_names_open_the_dialogs() {
    let ctx = Context::default();
    let mut a = grid_app(&ctx);
    a.execute("UV Unwrap");
    assert!(
        matches!(a.uv_dialog, Some(uv_dialogs::UvDialog::Unwrap(_))),
        "{}",
        a.status
    );
    a.uv_dialog = None;
    a.execute("Pack UVs");
    assert!(
        matches!(a.uv_dialog, Some(uv_dialogs::UvDialog::Pack(_))),
        "{}",
        a.status
    );
}

/// UV view (UVV-01, 04, 05): View > UV View, starting display, a click
/// selects in UV space, Select Connected follows the UV island, A fits.
#[test]
fn uv_view_selects_and_follows_islands() {
    let ctx = Context::default();
    let size = vec2(1440., 1000.);
    let mut a = grid_app(&ctx);
    // Two islands: cut the grid down the middle.
    a.run(Command::Mode(Mode::Edge));
    a.editor.scene.selection.edges = vec![(1, 4), (4, 7)].into();
    a.run(Command::UvUnwrap(
        operandi_core::uv_tools::UnwrapOptions::default(),
    ));
    a.run(Command::Mode(Mode::Polygon));
    a.run(Command::ClearSelection);
    a.toggle_uv_view();
    assert!(a.is_uv_view(a.active_view));
    draw(&mut a, &ctx, size, vec![]);
    let v = a.uv_views[&a.active_view].clone();
    assert_eq!(
        (v.center, v.zoom),
        (glam::DVec2::splat(0.5), uv_view::START_ZOOM)
    );
    // Click inside polygon 0's UVs.
    let rows = &a.editor.scene.active().unwrap().mesh.uv_maps["Texture"][0];
    let c = rows.iter().map(|p| p.unwrap()).sum::<glam::DVec2>() / rows.len() as f64;
    let at = v.to_screen(v.rect, c);
    click(&mut a, &ctx, size, at);
    assert_eq!(a.editor.scene.selection.faces, vec![0], "{}", a.status);
    // Select Connected: the island, not the whole mesh.
    a.run(Command::Selection(
        operandi_core::SelectionOperation::Connected,
    ));
    let n = a.editor.scene.selection.faces.len();
    assert!(n == 2, "island of {n} polygons: {}", a.status);
    // A frames the UVs.
    a.frame(false);
    assert_ne!(a.uv_views[&a.active_view].zoom, uv_view::START_ZOOM);
    // Back to 3D.
    a.toggle_uv_view();
    assert!(!a.is_uv_view(a.active_view));
}

/// A fresh window in a UV view of the grid cut down the middle into two
/// islands (left: polygons 0 and 2), in `mode`, and where to click on
/// polygon 0 (points 0, 3, 4, 1): point 0, edge 0-3 or its centre, all
/// inside the left island away from the cut. A fresh window per check, so
/// one check's clicks don't pair with the next one's.
fn two_island_uv_view(mode: Mode) -> (Context, Operandi, Pos2) {
    let ctx = Context::default();
    let mut a = grid_app(&ctx);
    a.run(Command::Mode(Mode::Edge));
    a.editor.scene.selection.edges = vec![(1, 4), (4, 7)].into();
    a.run(Command::UvUnwrap(
        operandi_core::uv_tools::UnwrapOptions::default(),
    ));
    a.run(Command::Mode(mode));
    a.run(Command::ClearSelection);
    a.toggle_uv_view();
    draw(&mut a, &ctx, UV_SIZE, vec![]);
    let v = a.uv_views[&a.active_view].clone();
    let row = a.editor.scene.active().unwrap().mesh.uv_maps["Texture"][0].clone();
    let uv = |k: usize| row[k].unwrap();
    let at = v.to_screen(
        v.rect,
        match mode {
            Mode::Vertex => uv(0),
            Mode::Edge => (uv(0) + uv(1)) / 2.,
            _ => (uv(0) + uv(1) + uv(2) + uv(3)) / 4.,
        },
    );
    (ctx, a, at)
}

const UV_SIZE: Vec2 = vec2(1440., 1000.);

#[test]
fn double_click_expands_selection_uv_islands() {
    let (ctx, mut a, at) = two_island_uv_view(Mode::Polygon);
    a.editor.scene.selection.faces = vec![0, 1].into();
    for _ in 0..2 {
        quick_click(&mut a, &ctx, UV_SIZE, at, Modifiers::NONE);
    }
    assert_eq!(a.editor.scene.selection.faces, vec![0, 1, 2, 3]);
}

/// #754: in a UV view a double-click on a point or polygon selects
/// its UV island (one more "Select Connected" undo step), not the 3D piece
/// and not just the component under the pointer.
#[test]
fn uv_view_double_click_selects_the_island() {
    for (mode, island) in [(Mode::Polygon, 2), (Mode::Vertex, 6)] {
        let (ctx, mut a, at) = two_island_uv_view(mode);
        let history = a.editor.history.undo.len();
        quick_click(&mut a, &ctx, UV_SIZE, at, Modifiers::NONE);
        let n = a.editor.scene.selection.component_count();
        assert_eq!(n, 1, "{mode:?}: {}", a.status);
        quick_click(&mut a, &ctx, UV_SIZE, at, Modifiers::NONE);
        let n = a.editor.scene.selection.component_count();
        assert_eq!(n, island, "{mode:?}: {}", a.status);
        assert_eq!(
            a.status,
            format!("Select Connected: {island} selected {mode:?}")
        );
        assert_eq!(a.editor.history.undo.len(), history + 2, "{mode:?}");
        a.run(Command::Undo);
        assert_eq!(a.editor.scene.selection.component_count(), 1, "{mode:?}");
    }
}

/// A boundary edge's loop follows the outline of its UV island, while
/// Select Connected still selects the interior edges as well (#754).
#[test]
fn uv_view_double_click_selects_the_boundary_loop() {
    let (ctx, mut a, at) = two_island_uv_view(Mode::Edge);
    let history = a.editor.history.undo.len();
    quick_click(&mut a, &ctx, UV_SIZE, at, Modifiers::NONE);
    assert_eq!(a.editor.scene.selection.edges.as_slice(), &[(0, 3)]);
    quick_click(&mut a, &ctx, UV_SIZE, at, Modifiers::NONE);
    let mut edges = a.editor.scene.selection.edges.to_vec();
    edges.sort_unstable();
    assert_eq!(edges, vec![(0, 1), (0, 3), (1, 4), (3, 6), (4, 7), (6, 7)]);
    let picks = a.editor.scene.selection.uv_edge_picks("Texture").unwrap();
    assert_eq!(picks.face((1, 4)), Some(0));
    assert_eq!(picks.face((4, 7)), Some(2));
    assert_eq!(a.status, "Select Loop: 6 selected Edge");
    assert_eq!(a.editor.history.undo.len(), history + 2);
    a.run(Command::Undo);
    assert_eq!(a.editor.scene.selection.edges.as_slice(), &[(0, 3)]);
    a.run(Command::Selection(SelectionOperation::Connected));
    assert_eq!(a.editor.scene.selection.component_count(), 7);
}

/// #754: Shift+double-click adds the island to a selection elsewhere.
#[test]
fn uv_view_shift_double_click_adds_the_island() {
    let (ctx, mut a, at) = two_island_uv_view(Mode::Polygon);
    // Polygon 1 is in the right island.
    a.editor.scene.selection.faces = vec![1].into();
    for _ in 0..2 {
        quick_click(&mut a, &ctx, UV_SIZE, at, Modifiers::SHIFT);
    }
    let faces = &a.editor.scene.selection.faces;
    assert!(
        [0, 1, 2].iter().all(|f| faces.contains(f)),
        "{faces:?}: {}",
        a.status
    );
}

/// #2129: a double-click walks the UV edge loop only. A UV seam stops
/// the walk even when the underlying 3D mesh continues across it.
#[test]
fn uv_edge_double_click_selects_loop_to_boundary() {
    for (cut, mods) in [
        (false, Modifiers::NONE),
        (true, Modifiers::NONE),
        (false, Modifiers::SHIFT),
    ] {
        let (ctx, mut a, _) = two_island_uv_view(Mode::Edge);
        if !cut {
            a.run(Command::UvUnwrap(
                operandi_core::uv_tools::UnwrapOptions::default(),
            ));
            draw(&mut a, &ctx, UV_SIZE, vec![]);
        }
        let v = &a.uv_views[&a.active_view];
        let row = &a.editor.scene.active().unwrap().mesh.uv_maps["Texture"][0];
        let at = v.to_screen(v.rect, (row[1].unwrap() + row[2].unwrap()) / 2.);
        if mods.shift {
            a.editor.scene.selection.edges = vec![(0, 1)].into();
        }
        for _ in 0..2 {
            quick_click(&mut a, &ctx, UV_SIZE, at, mods);
        }
        let expected = if cut {
            vec![(3, 4)]
        } else if mods.shift {
            vec![(0, 1), (3, 4), (4, 5)]
        } else {
            vec![(3, 4), (4, 5)]
        };
        assert_eq!(
            a.editor.scene.selection.edges.as_slice(),
            expected,
            "{}",
            a.status
        );
    }
}

/// A UV panel (`Pane::Uv`) draws UV space, can't switch to 3D, and its
/// copy keeps the map and framing.
#[test]
fn uv_panel_draws_uv_and_copies_its_state() {
    use operandi_layout::{Pane, Side};
    let ctx = Context::default();
    let size = vec2(1440., 1000.);
    let mut a = grid_app(&ctx);
    a.run(Command::UvUnwrap(
        operandi_core::uv_tools::UnwrapOptions::default(),
    ));
    let uv = a.views.new_viewport_key();
    a.views
        .insert_beside(Pane::Uv(uv), Pane::Viewport(0), Side::Left)
        .unwrap();
    draw(&mut a, &ctx, size, vec![]);
    assert!(a.is_uv_view(uv));
    a.activate_view(uv);
    a.toggle_uv_view();
    assert!(a.is_uv_view(uv), "a UV panel stays UV");
    a.frame(false);
    let framed = a.uv_views[&uv].zoom;
    let copy = a.copy_view(uv);
    assert_eq!(a.uv_views[&copy].zoom, framed);
}

/// Select Error UVs... (SEU-01, SEU-08): UV Map lists the selected map
/// first, OK runs the ticked checks once and the status line says what
/// they found; a run that checks nothing keeps the window open.
#[test]
fn select_error_uvs_dialog_runs_the_ticked_checks() {
    use crate::uv_ops_ui::OpDialog;
    let ctx = Context::default();
    let mut a = grid_app(&ctx);
    a.open_uv_op_dialog("errors");
    assert!(a.uv_dialog.is_none(), "no UV map yet");
    assert!(a.status.contains("no selected mesh has a UV map"));
    let square = |u: f64| {
        [(0., 0.), (1., 0.), (1., 1.), (0., 1.)]
            .map(|(x, y)| Some(glam::DVec2::new(u + x, y)))
            .to_vec()
    };
    // Polygons 0 and 1 overlap in "Clash"; "Clean" is the selected map.
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    for (name, second) in [("Clash", 0.5), ("Clean", 1.)] {
        let rows = [0., second, 4., 5.].map(square).to_vec();
        mesh.uv_maps.insert(name.into(), rows);
    }
    mesh.attributes.current_uv_map = Some("Clean".into());
    a.open_uv_op_dialog("errors");
    let Some(uv_dialogs::UvDialog::Op(form, kind)) = a.uv_dialog.take() else {
        panic!("Select Error UVs didn't open: {}", a.status);
    };
    assert_eq!(kind, OpDialog::Errors(vec!["Clean".into(), "Clash".into()]));
    let mut values = form.values.clone();
    assert!(values.bool("cross") && !values.bool("stacked"));
    let steps = a.editor.history.undo.len();
    a.uv_op_dialog_ok(&kind, &values).unwrap();
    assert_eq!(a.status, "Select Error UVs: No UV problems found");
    assert_eq!(a.editor.history.undo.len(), steps);
    values.set("map", form::Value::Choice(1));
    a.uv_op_dialog_ok(&kind, &values).unwrap();
    assert_eq!(a.status, "Select Error UVs: 2 polygons with UV problems");
    assert_eq!(a.editor.scene.selection.faces, vec![0, 1]);
    assert_eq!(a.editor.history.undo.len(), steps + 1);
    for check in ["cross", "self", "flipped", "zero"] {
        values.set(check, form::Value::Bool(false));
    }
    let error = a.uv_op_dialog_ok(&kind, &values).unwrap_err();
    assert!(error.contains("tick at least one check"), "{error}");
}

/// Select Error UVs... (SEU-01): OK keeps the ticks and the map for next
/// time, even with another map selected; Cancel keeps nothing.
#[test]
fn select_error_uvs_dialog_remembers_after_ok_only() {
    use uv_dialogs::UvDialog;
    fn open(a: &mut Operandi) -> &mut form::Dialog {
        a.open_uv_op_dialog("errors");
        match &mut a.uv_dialog {
            Some(UvDialog::Op(form, _)) => form,
            _ => panic!("Select Error UVs didn't open: {}", a.status),
        }
    }
    /// The offered map's name and whether Stacked is ticked.
    fn offered(a: &Operandi) -> (String, bool) {
        let Some(UvDialog::Op(form, uv_ops_ui::OpDialog::Errors(maps))) = &a.uv_dialog else {
            panic!("the window isn't open");
        };
        let map = maps[form.values.choice("map")].clone();
        (map, form.values.bool("stacked"))
    }
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let close = |a: &mut Operandi, with: Key| {
        draw(a, &ctx, size, vec![]);
        draw(a, &ctx, size, vec![key(with)]);
        assert!(a.uv_dialog.is_none(), "still open: {}", a.status);
    };
    let select = |a: &mut Operandi, name: &str| {
        let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
        mesh.attributes.current_uv_map = Some(name.into());
    };
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    for name in ["One", "Two"] {
        mesh.uv_maps.insert(name.into(), vec![vec![None; 4]; 4]);
    }
    select(&mut a, "Two");
    for (closed_with, next) in [(Key::Escape, ("Two", false)), (Key::Enter, ("One", true))] {
        let form = open(&mut a);
        form.values.set("map", form::Value::Choice(1));
        form.values.set("stacked", form::Value::Bool(true));
        assert_eq!(offered(&a), ("One".into(), true));
        close(&mut a, closed_with);
        open(&mut a);
        assert_eq!(offered(&a), (next.0.into(), next.1), "{closed_with:?}");
        close(&mut a, Key::Escape);
    }
    // By name: the last map is found wherever it is in the list.
    select(&mut a, "One");
    open(&mut a);
    assert_eq!(offered(&a), ("One".into(), true));
    close(&mut a, Key::Escape);
    // A mesh without the last map: back to its selected map.
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    mesh.uv_maps.remove("One");
    select(&mut a, "Two");
    open(&mut a);
    assert_eq!(offered(&a), ("Two".into(), true));
}

/// Every other UV option window: OK keeps its values for next time, Cancel
/// leaves the last OK'd ones; Set UV Value's numbers start at 0 again.
#[test]
fn uv_option_windows_remember_after_ok_only() {
    fn values(a: &mut Operandi) -> &mut form::Dialog {
        match &mut a.uv_dialog {
            Some(uv_dialogs::UvDialog::Op(form, _)) => form,
            _ => panic!("the window didn't open: {}", a.status),
        }
    }
    /// Moves every row that remembers one step off its present value.
    fn change(form: &mut form::Dialog) {
        for row in form.rows.clone().iter().filter(|r| r.remember) {
            let new = match (&row.kind, form.values.get(&row.key).unwrap()) {
                (_, form::Value::Bool(on)) => form::Value::Bool(!on),
                (_, form::Value::Number(n)) => form::Value::Number(n + 1.),
                (
                    form::Kind::Choice(names) | form::Kind::Segments(names),
                    form::Value::Choice(i),
                ) => form::Value::Choice((i + 1) % names.len()),
                other => panic!("{}: {other:?}", row.key),
            };
            form.values.set(&row.key, new);
        }
    }
    let ctx = Context::default();
    let size = vec2(1440., 900.);
    let mut a = grid_app(&ctx);
    let close = |a: &mut Operandi, key: Key| {
        draw(a, &ctx, size, vec![]);
        let press = Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        draw(a, &ctx, size, vec![press]);
        assert!(a.uv_dialog.is_none(), "still open: {}", a.status);
    };
    let square = [(0., 0.), (1., 0.), (1., 1.), (0., 1.)]
        .map(|(u, v)| Some(glam::DVec2::new(u, v)))
        .to_vec();
    let mesh = &mut a.editor.scene.active_mut().unwrap().mesh;
    mesh.uv_maps.insert("Texture".into(), vec![square; 4]);
    mesh.attributes.current_uv_map = Some("Texture".into());
    // Real World Size goes first: it stays open on the flat UVs that Set UV
    // Value leaves.
    for word in [
        "realWorldSize",
        "split",
        "sew",
        "moveSew",
        "setValue",
        "paste",
        "quickAlign",
        "orient",
        "symmetrize",
        "toOrigin",
        "selectTile",
    ] {
        a.open_uv_op_dialog(word);
        let first = values(&mut a).values.clone();
        change(values(&mut a));
        let mut kept = values(&mut a).values.clone();
        assert_ne!(kept, first, "{word}");
        if word == "setValue" {
            values(&mut a).values.set("u", form::Value::Number(0.5));
        }
        close(&mut a, Key::Enter);
        a.open_uv_op_dialog(word);
        if word == "setValue" {
            kept.set("u", form::Value::Number(0.));
        }
        assert_eq!(values(&mut a).values, kept, "{word} after OK");
        change(values(&mut a));
        close(&mut a, Key::Escape);
        a.open_uv_op_dialog(word);
        assert_eq!(values(&mut a).values, kept, "{word} after Cancel");
        close(&mut a, Key::Escape);
    }
}
