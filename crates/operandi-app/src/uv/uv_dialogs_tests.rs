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

/// #754: in a UV view a double-click on a point, edge or polygon selects
/// its UV island (one more "Select Connected" undo step), not the 3D piece
/// and not just the component under the pointer.
#[test]
fn uv_view_double_click_selects_the_island() {
    for (mode, island) in [(Mode::Polygon, 2), (Mode::Vertex, 6), (Mode::Edge, 7)] {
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
