//! The Mesh Stack tab through the real panel (Mesh Stack v1, MO-10..28).
use crate::mesh_stack_ui::OpKey;
use crate::tests::{draw, key, pointer};
use crate::*;
use operandi_core::mesh_stack_editor::OpRow;

const SIZE: Vec2 = vec2(1440., 900.);

/// An empty mesh with a Cube and a Triangulate op, Mesh Stack tab in front.
fn stacked() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    a.run(Command::MeshOpCreate("pmodel.triangulate.item".into()));
    let id = a.editor.scene.items[0].id;
    let page = a
        .upper_frame
        .tabs
        .iter()
        .position(|k| *k == panel_registry::PanelKind::MeshStack)
        .expect("the Mesh Stack tab is in the default layout");
    a.upper_frame.show_page(page);
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, id)
}
fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(
        a,
        ctx,
        SIZE,
        vec![
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    draw(a, ctx, SIZE, vec![]);
}
fn ops(a: &Operandi) -> Vec<String> {
    a.editor.scene.items[0]
        .mesh_stack
        .as_ref()
        .map_or_else(Vec::new, |s| {
            s.ops.iter().map(|o| o.kind.type_id().to_string()).collect()
        })
}

#[test]
fn the_list_shows_ops_top_down_with_the_base_mesh_last() {
    let (a, _, id) = stacked();
    let keys: Vec<OpKey> = a.mesh_stack_tree.rects.iter().map(|(k, _)| *k).collect();
    let stack = a.editor.scene.items[0].mesh_stack.as_ref().unwrap();
    assert_eq!(
        keys,
        vec![
            // MOL-01: the mesh on top, its ops one level in.
            OpKey::Mesh(id),
            OpKey::Op(id, stack.ops[1].id),
            OpKey::Op(id, stack.ops[0].id),
            OpKey::Base(id)
        ]
    );
}

#[test]
fn clicking_rows_selects_them_and_the_eye_turns_an_op_off() {
    let (mut a, ctx, id) = stacked();
    let base = a.mesh_stack_tree.rects.last().unwrap().1.center();
    click(&mut a, &ctx, base);
    assert_eq!(a.editor.meshop_row, Some(OpRow { item: id, op: None }));
    let top = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[1].id;
    let eye = a.mesh_stack_tree.cells[&(OpKey::Op(id, top), 0)].center();
    click(&mut a, &ctx, eye);
    assert!(!a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[1].enabled);
    let item = a.editor.scene.items[0].clone();
    assert_eq!(
        a.editor
            .mesh_stack
            .current(&a.editor.scene, &item)
            .unwrap()
            .mesh
            .faces
            .len(),
        6
    );
    a.run(Command::Undo);
    assert!(a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[1].enabled);
}

#[test]
fn a_driven_switch_shows_what_runs_and_its_eye_is_refused() {
    use crate::tree_list::Cell;
    use operandi_core::step_switch::DRIVEN;
    let (mut a, ctx, id) = stacked();
    let locator = a.editor.scene.add_locator().unwrap();
    let top = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[1].id;
    a.execute(&format!(
        "operandi.rig.linkAdd driven:{id}:op{top}.enabled driver:{locator}:pos.X"
    ));
    a.editor.scene.select_item(Some(id));
    draw(&mut a, &ctx, SIZE, vec![]);
    // The locator is at 0: off now, though the step's own switch is on.
    let item = a.editor.scene.items[0].clone();
    let rows = a.mesh_stack_rows(&item, None, false);
    let row = rows.iter().find(|r| r.key == OpKey::Op(id, top)).unwrap();
    let Cell::Toggle { on, tip, dimmed } = &row.cells[0] else {
        panic!("the eye is a toggle");
    };
    assert!(!on && *dimmed && row.style.dimmed);
    assert_eq!(tip.as_str(), DRIVEN);
    let before = a.editor.scene.clone();
    let eye = a.mesh_stack_tree.cells[&(OpKey::Op(id, top), 0)].center();
    click(&mut a, &ctx, eye);
    assert_eq!(a.editor.scene, before);
}

#[test]
fn edit_base_mesh_draws_the_base_and_leaving_it_draws_the_result() {
    let (mut a, ctx, id) = stacked();
    a.run(Command::MeshOpEditBase { item: id, on: true });
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.editor.base_edit, Some(id));
    assert!(
        a.editor.evaluated_display().is_none(),
        "the Base Mesh is drawn"
    );
    a.run(Command::MeshOpEditBase {
        item: id,
        on: false,
    });
    let shown = a.editor.evaluated_display().unwrap();
    assert_eq!(shown.items[0].mesh.faces.len(), 12, "the result is drawn");
}

#[test]
fn the_views_count_the_result_s_triangles() {
    let (a, _, _) = stacked();
    // The result: the cube triangulated, 12 triangles (the base is empty).
    assert_eq!(a.drawn_triangles(), 12);
}

#[test]
fn freeze_from_the_row_menu_command_bakes_the_stack() {
    let (mut a, ctx, _) = stacked();
    a.run(Command::MeshOpFreezeAll);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(ops(&a).is_empty());
    assert_eq!(a.editor.scene.items[0].mesh.faces.len(), 12);
}

#[test]
fn a_selected_op_shows_its_values_in_the_properties_panel() {
    let (mut a, ctx, _) = stacked();
    // Row 0 is the mesh (MOL-01); the top op is under it.
    let top = a.mesh_stack_tree.rects[1].1.center();
    click(&mut a, &ctx, top);
    assert_eq!(a.property_tabs(), [crate::mesh_stack_ui::MESH_OP_TAB]);
    // Select the Bevel instead and check its rows are drawn there.
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    assert!(rects.contains_key("Shift"), "{:?}", rects.keys());
    assert!(rects.contains_key("Group Polygons"));
    // The Base Mesh row (or another front tab) is the item's own panel.
    let base = a.mesh_stack_tree.rects.last().unwrap().1.center();
    click(&mut a, &ctx, base);
    assert_ne!(a.property_tabs(), [crate::mesh_stack_ui::MESH_OP_TAB]);
}

#[test]
fn frame_all_frames_a_mesh_stack_result() {
    // Jason 2026-11-17: Frame All did nothing with only a Mesh Stack item.
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    let item = a.editor.scene.items[0].id;
    let op = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    let mut v = serde_json::Map::new();
    v.insert("cenX".into(), 10.0.into());
    a.run(Command::MeshOpSet {
        op: operandi_core::mesh_stack_editor::OpRef { item, op },
        values: v,
    });
    a.frame(false);
    assert!(
        (a.camera.target.x - 10.).abs() < 1e-9,
        "{}",
        a.camera.target
    );
    // Frame Selection with the item selected (Items mode) frames it too.
    a.run(Command::Mode(Mode::Item));
    a.camera.target = glam::DVec3::ZERO;
    a.frame(true);
    assert!(
        (a.camera.target.x - 10.).abs() < 1e-9,
        "{}",
        a.camera.target
    );
}

#[test]
fn ab_5_add_operator_files_ops_in_the_mesh_operations_tree() {
    let c = crate::mesh_stack_ui::operator_catalog();
    let folder_of = |label: &str| {
        c.entries
            .iter()
            .find(|e| e.label == label)
            .unwrap_or_else(|| panic!("{label} missing"))
            .folder
            .join("/")
    };
    for (label, folder) in [
        ("Cube", "Mesh Operations/Create/Primitives"),
        ("Create Vertex", "Mesh Operations/Create"),
        ("Polygon Unify", "Mesh Operations/Deform"),
        ("Jitter", "Mesh Operations/Deform"),
        ("Radial Array", "Mesh Operations/Duplicate"),
        ("Edge Subdivide", "Mesh Operations/Edge"),
        ("Boolean", "Mesh Operations/Edit"),
        ("Merge Meshes", "Mesh Operations/Edit"),
        ("Polygon Reduce", "Mesh Operations/Polygon"),
        ("Flip Polygons", "Mesh Operations/Polygon"),
        ("UV Unwrap", "Mesh Operations/UV"),
        ("Vertex Bevel", "Mesh Operations/Vertex"),
        ("Circle", "Mesh Operations/Create/Curves"),
        ("UV Fit", "Mesh Operations/UV"),
        ("UV Rectangle", "Mesh Operations/UV"),
        ("Transfer Vertex Map", "Mesh Operations/Vertex Map"),
        ("Edges to Curves", "Mesh Operations/Edge"),
        ("UV Transform", "Mesh Operations/Deform"),
        ("Bend", "Deformers"),
        ("Lattice", "Deformers"),
    ] {
        assert_eq!(folder_of(label), folder, "{label}");
    }
    // The roots in order (AB-01); empty ones (Assemblies) don't show
    // (AB-41).
    let folders = c.folders();
    let roots: Vec<_> = folders.iter().filter(|f| f.len() == 1).collect();
    assert_eq!(roots, [&["Mesh Operations"], &["Deformers"]]);
}

/// A step's folder path is split by a plain `/`. A " / " or a "›" made a
/// second UV folder and a "Create › Curves" folder beside Create.
#[test]
fn add_operator_folder_names_are_clean() {
    let c = crate::mesh_stack_ui::operator_catalog();
    for name in c.folders().iter().flatten() {
        assert_eq!(name, name.trim(), "spaces around a folder's name");
        assert!(!name.is_empty() && !name.contains('›'), "{name:?}");
    }
}

#[test]
fn ab_50_add_item_lists_what_operandi_makes() {
    let c = crate::item_list_ui::item_catalog();
    let mesh = c.entries.iter().find(|e| e.label == "Mesh").unwrap();
    assert_eq!(mesh.folder, ["Items"]);
    let spot = c.entries.iter().find(|e| e.label == "Spot Light").unwrap();
    assert_eq!(spot.folder, ["Items", "Lights"]);
    assert!(
        c.entries.iter().all(|e| e.label != "Bend Effector"),
        "not built: not listed"
    );
}

#[test]
fn add_operator_opens_the_browser_and_double_click_adds() {
    let (mut a, ctx, id) = stacked();
    let before = a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .len();
    a.add_browsers
        .entry(crate::mesh_stack_ui::ADD_OPERATOR)
        .or_insert_with(|| {
            (
                Default::default(),
                egui::Rect::from_min_size(pos2(1000., 200.), vec2(80., 20.)),
            )
        })
        .0
        .open = true;
    draw(&mut a, &ctx, SIZE, vec![]);
    // Search for Cube and double-click its row.
    a.add_browsers
        .get_mut(crate::mesh_stack_ui::ADD_OPERATOR)
        .unwrap()
        .0
        .search = "Cube".into();
    draw(&mut a, &ctx, SIZE, vec![]);
    // Enter on a selected row adds it (AB-22).
    a.add_browsers
        .get_mut(crate::mesh_stack_ui::ADD_OPERATOR)
        .unwrap()
        .0
        .selected = Some("prim.cube.item".into());
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );
    let after = a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap()
        .ops
        .len();
    assert_eq!(after, before + 1);
    assert!(
        !a.add_browsers[crate::mesh_stack_ui::ADD_OPERATOR].0.open,
        "unpinned: it closes"
    );
}

#[test]
fn ab_10_11_the_browser_is_a_450_by_600_pop_over_with_two_vertical_columns() {
    // Jason 2026-11-17: it stretched across the window with everything on
    // one row.
    let (mut a, ctx, _) = stacked();
    a.add_browsers
        .entry(crate::mesh_stack_ui::ADD_OPERATOR)
        .or_insert_with(|| {
            (
                Default::default(),
                egui::Rect::from_min_size(pos2(900., 120.), vec2(90., 20.)),
            )
        })
        .0
        .open = true;
    draw(&mut a, &ctx, SIZE, vec![]);
    crate::add_browser::RECTS.with(|r| r.borrow_mut().clear());
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::add_browser::RECTS.with(|r| r.borrow().clone());
    let get = |k: &str| {
        rects
            .iter()
            .rev()
            .find(|(t, _)| t == k)
            .map(|(_, r)| *r)
            .unwrap_or_else(|| {
                panic!(
                    "{k} not drawn: {:?}",
                    rects.iter().map(|(t, _)| t).collect::<Vec<_>>()
                )
            })
    };
    let window = get("window");
    assert!(
        (window.width() - 450.).abs() < 2. && (window.height() - 600.).abs() < 2.,
        "{window:?}"
    );
    // Directories: one column, rows stacked downwards, inside the left 36 %.
    let root = get("dir:Mesh Operations");
    let polygon = get("dir:Mesh Operations/Polygon");
    assert!(polygon.top() > root.bottom() - 1., "{root:?} {polygon:?}");
    assert!(polygon.right() < window.left() + window.width() * 0.45);
    // Names: right of the divider, headers and entries stacked downwards.
    let header = get("group:Mesh Operations/Create/Primitives");
    let cube = get("entry:Cube");
    let cylinder = get("entry:Cylinder");
    assert!(header.left() > root.right(), "{header:?} right of {root:?}");
    assert!(cube.top() > header.bottom() - 1. && cylinder.top() > cube.bottom() - 1.);
    assert!((cube.left() - cylinder.left()).abs() < 1., "one column");
    assert!(cube.right() <= window.right() + 1.);
}

#[test]
fn every_op_icon_name_is_a_generator_icon() {
    // Ops with no direct-tool icon use the default cube (Jason).
    let generic = [
        "pmodel.invertPolys.item",
        "pmodel.unifyPolygons.item",
        "delete.meshop.item",
        "meshcleanup.tool.item",
        // Teapot is a menu item with no tool icon.
        "prim.teapot.item",
        // Relax Mesh is a small text button with no icon (DEFORM §1).
        "sculpt.relaxMesh.item",
        // Stash (NG-288a) is Operandi's own step with no tool to borrow
        // an icon from; the cube stands in until the icon studio makes one.
        "operandi.stash.meshop",
    ];
    for d in operandi_core::mesh_stack::op_defs() {
        if d.id().starts_with("test.") || generic.contains(&d.id()) {
            continue;
        }
        assert!(
            crate::mesh_stack_ui::op_icon(d.id()).is_some(),
            "{} has no icon",
            d.id()
        );
    }
}

#[test]
fn dforms_step_has_its_own_picture() {
    // It borrowed Bend's until its violet studio render came (2026-12-31).
    let icon = |id| crate::mesh_stack_ui::op_icon(id);
    assert_eq!(
        icon("deform.bendBox.item"),
        Some(crate::icons::Icon::BendPlusPlus)
    );
    assert_ne!(icon("deform.bendBox.item"), icon("deform.bend.item"));
}

#[test]
fn the_add_browser_drags_by_its_title_bar_and_the_circle_pins_it() {
    // Jason 2026-11-17: our popup rules, movable, nothing spilling out.
    let (mut a, ctx, _) = stacked();
    a.add_browsers
        .entry(crate::mesh_stack_ui::ADD_OPERATOR)
        .or_insert_with(|| {
            (
                Default::default(),
                egui::Rect::from_min_size(pos2(900., 120.), vec2(90., 20.)),
            )
        })
        .0
        .open = true;
    let window = || {
        crate::add_browser::RECTS.with(|r| {
            r.borrow()
                .iter()
                .rev()
                .find(|(t, _)| t == "window")
                .map(|(_, r)| *r)
                .unwrap()
        })
    };
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let before = window();
    // Drag the title bar left of centre (clear of the circle).
    let grab = pos2(before.left() + 60., before.top() + 14.);
    let to = grab + vec2(-200., 40.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(grab)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(grab, true, Modifiers::NONE)],
    );
    for k in 1..=4 {
        let p = grab + (to - grab) * (k as f32 / 4.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(to, false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let after = window();
    assert!(
        (after.left() - (before.left() - 200.)).abs() < 3.
            && (after.top() - (before.top() + 40.)).abs() < 3.,
        "{before:?} -> {after:?}"
    );
    let state = &a.add_browsers[crate::mesh_stack_ui::ADD_OPERATOR].0;
    assert!(state.open && state.place.is_some());
    // Every row stays inside the window.
    crate::add_browser::RECTS.with(|r| r.borrow_mut().clear());
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::add_browser::RECTS.with(|r| r.borrow().clone());
    let w = window();
    for (t, r) in rects
        .iter()
        .filter(|(t, _)| t.starts_with("group:") || t.starts_with("dir:"))
    {
        assert!(r.right() <= w.right() + 1., "{t} {r:?} outside {w:?}");
    }
}

/// Bug report #5: in Item mode the Add Mesh Operation browser vanished on
/// the first click inside it. On the shipped Model layout the 3D view is
/// drawn before the Mesh Stack panel, so the view read the press before the
/// panel's browser claimed the pointer that frame (`menu_owned_input`): the
/// click in the search field deselected the mesh under the browser, and the
/// Mesh Stack (and its browser) went away. A press on any window above a
/// view belongs to that window, whatever order things are drawn in.
#[test]
fn a_click_in_the_add_operator_browser_over_a_view_stays_in_the_browser() {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.execute("layout.restore Model");
    assert!(a.layouts.mixed_dock, "the view draws before the dock panel");
    let id = a.editor.scene.items[0].id;
    a.run(Command::Mode(Mode::Item));
    let page = a
        .upper_frame
        .tabs
        .iter()
        .position(|k| *k == panel_registry::PanelKind::MeshStack)
        .expect("the Mesh Stack tab is in the Model layout");
    a.upper_frame.show_page(page);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(a.editor.scene.active().is_some_and(|i| i.id == id));
    // Opened from a button on the right, so it opens to its left, over the view.
    let anchor = egui::Rect::from_min_size(pos2(1300., 200.), vec2(90., 20.));
    a.add_browsers
        .entry(crate::mesh_stack_ui::ADD_OPERATOR)
        .or_insert_with(|| (Default::default(), anchor))
        .0
        .open = true;
    crate::add_browser::RECTS.with(|r| r.borrow_mut().clear());
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let drawn = |name: &str| {
        crate::add_browser::RECTS.with(|r| {
            r.borrow()
                .iter()
                .rev()
                .find(|(t, _)| t.starts_with(name))
                .map(|(_, r)| *r)
                .unwrap_or_else(|| panic!("the browser drew {name}"))
        })
    };
    let (window, field, row) = (drawn("window"), drawn("search"), drawn("dir:"));
    // The reporter clicked in the search field, over the 3D view; then
    // empty space low in the browser, and a folder row.
    for (what, at) in [
        (
            "the search field",
            pos2(field.left() + 30., field.center().y),
        ),
        (
            "empty space",
            pos2(window.left() + 20., window.bottom() - 12.),
        ),
        ("a folder row", pos2(row.left() + 20., row.center().y)),
    ] {
        assert!(
            a.viewport_rect.contains(at),
            "{what}: {at:?} {:?}",
            a.viewport_rect
        );
        click(&mut a, &ctx, at);
        assert!(
            a.editor.scene.active().is_some_and(|i| i.id == id),
            "{what}: the mesh under the browser stays selected"
        );
        assert!(
            a.add_browsers[crate::mesh_stack_ui::ADD_OPERATOR].0.open,
            "{what}: the browser stays open"
        );
    }
}

/// Tall enough that the Select by Plane rows fit on screen.
pub(super) const TALL: Vec2 = vec2(1440., 1800.);

/// Replace a number field's text and confirm it with Return.
pub(super) fn type_into(a: &mut Operandi, ctx: &Context, at: Pos2, new: &str) {
    draw(a, ctx, TALL, vec![Event::PointerMoved(at)]);
    draw(
        a,
        ctx,
        TALL,
        vec![
            pointer(at, true, Modifiers::NONE),
            pointer(at, false, Modifiers::NONE),
        ],
    );
    let mut events = vec![key(Key::End)];
    events.extend((0..24).map(|_| key(Key::Backspace)));
    events.push(Event::Text(new.into()));
    draw(a, ctx, TALL, events);
    draw(a, ctx, TALL, vec![key(Key::Enter)]);
    draw(a, ctx, TALL, vec![]);
}

#[test]
fn select_by_plane_position_and_normal_fields_are_separate() {
    // GitHub #21: Position Y/Z and Normal Y/Z shared their "Y"/"Z" fields.
    use operandi_core::meshop_selection::{SelKind, SelOp};
    let (mut a, ctx, id) = stacked();
    a.run(Command::MeshOpCreate("poly.bevel.item".into()));
    let (_, op) = a.selected_mesh_op().expect("the new Bevel is selected");
    let plane = SelKind::menu()
        .into_iter()
        .find(|(l, _)| *l == "Select by Plane")
        .unwrap()
        .1;
    a.run(Command::MeshOpSelOp {
        op: operandi_core::mesh_stack_editor::OpRef { item: id, op },
        edit: operandi_core::mesh_stack_editor::SelOpEdit::Add(SelOp::new(plane)),
    });
    // MSS-03: the row's values are on its own tab.
    a.pick_op_selection(operandi_core::mesh_stack_editor::OpRef { item: id, op }, 0);
    let values = |a: &Operandi| {
        let stack = a.editor.scene.items[0].mesh_stack.as_ref().unwrap();
        let o = stack.ops.iter().find(|o| o.id == op).unwrap();
        match o.selection_rows(&a.editor.scene.selection_items)[0]
            .clone()
            .unwrap()
            .kind
        {
            SelKind::Plane {
                x,
                y,
                z,
                nx,
                ny,
                nz,
                ..
            } => [x, y, z, nx, ny, nz],
            k => panic!("{k:?}"),
        }
    };
    let field = |a: &mut Operandi, name: &str| {
        crate::ui_inventory::take_rects();
        draw(a, &ctx, TALL, vec![]);
        let rects = crate::ui_inventory::take_rects();
        rects
            .get(name)
            .unwrap_or_else(|| panic!("{name} in {:?}", rects.keys()))
            .center()
    };
    let start = values(&a);
    let at = field(&mut a, "Normal Z");
    type_into(&mut a, &ctx, at, "2");
    let after = values(&a);
    assert_eq!(
        after[5], 2.0,
        "Normal Z took the value: {after:?} ({})",
        a.status
    );
    assert_eq!(after[..3], start[..3], "Position untouched: {after:?}");
    let at = field(&mut a, "Position Y");
    type_into(&mut a, &ctx, at, "3");
    let after = values(&a);
    assert_eq!(after[1], 3.0, "Position Y took the value: {after:?}");
    assert_eq!(
        after[3..],
        [start[3], start[4], 2.0],
        "Normal untouched: {after:?}"
    );
}

#[test]
fn merge_meshes_switches_toggle_from_the_panel() {
    // GitHub #36: the Merge Meshes check boxes did nothing when clicked.
    let (mut a, ctx, source) = stacked();
    a.run(Command::NewMesh);
    let target = a.editor.scene.items.last().unwrap().id;
    a.editor.scene.select_item(Some(target));
    a.run(Command::MeshOpCreate("pmodel.meshmerge".into()));
    let (_, op) = a
        .selected_mesh_op()
        .expect("the new Merge Meshes is selected");
    let r = operandi_core::mesh_stack_editor::OpRef { item: target, op };
    let mut v = serde_json::Map::new();
    v.insert("sources".into(), vec![source].into());
    a.run(Command::MeshOpSet { op: r, values: v });
    let value = |a: &Operandi, key: &str| {
        let item = a.editor.scene.item(target).unwrap();
        let stack = item.mesh_stack.as_ref().unwrap();
        let o = stack.ops.iter().find(|o| o.id == op).unwrap();
        o.kind.values()[key].as_bool().unwrap()
    };
    for (label, key) in [("Polygon Tags", "copyPtag"), ("Faces", "face")] {
        crate::ui_inventory::take_rects();
        draw(&mut a, &ctx, TALL, vec![]);
        let rects = crate::ui_inventory::take_rects();
        let at = rects
            .get(label)
            .unwrap_or_else(|| panic!("{label} in {:?}", rects.keys()))
            .center();
        let before = value(&a, key);
        for events in [
            vec![Event::PointerMoved(at)],
            vec![
                pointer(at, true, Modifiers::NONE),
                pointer(at, false, Modifiers::NONE),
            ],
            vec![],
        ] {
            draw(&mut a, &ctx, TALL, events);
        }
        assert_eq!(value(&a, key), !before, "{label}: {}", a.status);
    }
}

/// GitHub #3034: Merge Meshes' panel offers item groups as sources and a
/// source's steps as Mesh Layers, and says why a group adds nothing.
#[test]
fn merge_meshes_offers_groups_and_layers() {
    let (mut a, ctx, source) = stacked();
    a.run(Command::NewGroup {
        name: Some("Rocks".into()),
        members: vec![source],
    });
    let group = a.editor.scene.groups.last().unwrap().id;
    a.run(Command::NewMesh);
    let target = a.editor.scene.items.last().unwrap().id;
    a.editor.scene.select_item(Some(target));
    let id = operandi_core::mesh_stack_items::MERGE_MESHES_OP;
    let def = operandi_core::meshop_types::op_def(id).unwrap();
    let lists = |sources: Vec<u64>| {
        let values = serde_json::json!({ "sources": sources });
        a.field_lists(a.editor.scene.item(target).unwrap(), &*def, &values)
    };
    let list = lists(vec![source]);
    assert!(list.meshes.contains(&(group, "Rocks (group)".into())));
    let labels: Vec<&str> = list.layers.iter().map(|(_, l)| l.as_str()).collect();
    assert_eq!(labels, ["(none)", "Triangulate", "Cube", "Base Mesh"]);
    assert_eq!(lists(vec![]).layers.len(), 1, "no source, nothing to pick");
    // Boolean doesn't take groups.
    let boolean = operandi_core::mesh_stack_items::BOOLEAN_OP;
    let def = operandi_core::meshop_types::op_def(boolean).unwrap();
    let values = serde_json::json!({});
    let list = a.field_lists(a.editor.scene.item(target).unwrap(), &*def, &values);
    assert!(list.meshes.iter().all(|(id, _)| *id != group));

    // MMS-14: the list reads from the bottom up, numbered as Index counts.
    a.run(Command::MeshOpCreate(id.into()));
    let (_, op) = a.selected_mesh_op().unwrap();
    let op = operandi_core::mesh_stack_editor::OpRef { item: target, op };
    let mut values = serde_json::Map::new();
    values.insert("sources".into(), vec![source, group].into());
    a.run(Command::MeshOpSet { op, values });
    draw(&mut a, &ctx, TALL, vec![]);
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, TALL, vec![]);
    let rects = crate::ui_inventory::take_rects();
    let y = |name: &str| rects.get(name).unwrap_or_else(|| panic!("{name}")).min.y;
    assert!(y("Source 1") < y("Source 0") && y("Source 0") < y("Add Source"));

    // MMS-10, MMS-03: a new one comes in first, a known one stays put.
    let mut ids = vec![1, 2];
    for new in [3, 2, 0] {
        crate::mesh_stack_ui::add_source(&mut ids, new);
    }
    assert_eq!(ids, [3, 1, 2]);
}

/// MU-16 (Jason, 2026-11-29): selecting a muscle item shows its Muscle
/// step in Properties with the Items list in front; no trip to the Mesh
/// Stack tab.
#[test]
fn a_selected_muscle_shows_its_muscle_step_in_item_properties() {
    let mut a = Operandi::empty();
    a.run(Command::AddItem(
        operandi_core::item_list::AddItemKind::Muscle,
    ));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_ne!(a.property_tabs(), [crate::mesh_stack_ui::MESH_OP_TAB]);
    crate::ui_inventory::take_rects();
    draw(&mut a, &ctx, SIZE, vec![]);
    let rects = crate::ui_inventory::take_rects();
    for row in ["Radius", "Tension", "Jiggle", "Set Rest"] {
        assert!(rects.contains_key(row), "{row}: {:?}", rects.keys());
    }
    // A plain mesh keeps Subdivision; a muscle has no use for it.
    assert!(!rects.contains_key("Subdivision Level"));
}

/// A primitive tool on a Mesh Stack item leaves the stack's result on the
/// graphics card: the result's polygons aren't the tool's, so none take
/// the new-polygon colour and nothing is projected on the CPU each frame
/// (Steve's 1.5M-polygon Array with the Cube tool, 2026-11-29). A plain
/// mesh still draws the tool's polygons itself.
#[test]
fn a_primitive_tool_on_a_stacked_mesh_leaves_its_result_on_the_graphics_card() {
    let (mut a, ctx, _) = stacked();
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let shown = a
        .editor
        .shown_display()
        .expect("the stack's result is shown");
    assert_eq!(a.primitive_live_item(&shown), None);

    let mut plain = Operandi::empty();
    plain.run(Command::NewMesh);
    plain.activate(Tool::Box);
    draw(&mut plain, &ctx, SIZE, vec![]);
    let plain_id = plain.editor.scene.items[0].id;
    let scene = plain.editor.scene.clone();
    assert_eq!(plain.primitive_live_item(&scene), Some(plain_id));
}

/// Probe: frame time with the Cube tool live on a big stacked scene.
/// `OPERANDI_PROBE_SCENE=<scene.opscene> cargo test --release -p operandi-app
/// cube_tool_frames_on_a_big_stack -- --ignored --nocapture`
#[test]
#[ignore]
fn cube_tool_frames_on_a_big_stack() {
    let Ok(path) = std::env::var("OPERANDI_PROBE_SCENE") else {
        return;
    };
    let mut a = Operandi::empty();
    a.force_resident = true;
    a.execute(&format!("OPEN {path}"));
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let time = |a: &mut Operandi| {
        let t = std::time::Instant::now();
        for k in 0..5 {
            let at = pos2(700. + k as f32 * 7., 450.);
            draw(a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
        }
        t.elapsed() / 5
    };
    let idle = time(&mut a);
    a.activate(Tool::Box);
    draw(&mut a, &ctx, SIZE, vec![]);
    let live = time(&mut a);
    eprintln!("frame: no tool {idle:?}, Cube tool live {live:?}");
}

/// MSS-30: a click on the stack's result selects there, and the readouts
/// count it (Jason's GUI check, 2026-11-30: "All Polygons" stayed).
#[test]
fn a_click_on_the_result_selects_and_is_counted() {
    let (mut a, _, id) = stacked();
    a.run(Command::Mode(Mode::Polygon));
    let r = Rect::from_min_size(Pos2::ZERO, vec2(800., 600.));
    let at = a.camera.project(glam::DVec3::ZERO, r).unwrap().0;
    let _ = a.pick_component(at, r);
    a.editor.mesh_stack.wait();
    assert!(a.select_at(at, r, Modifiers::NONE));
    let on_stack = a.editor.scene.selection.on_stack.as_deref().unwrap();
    assert_eq!((on_stack.item, on_stack.faces.len()), (id, 1));
    assert_eq!(a.selection_summary(), "1 Polygon");
    assert!(a.status.starts_with("1 selected"), "{}", a.status);
    let shown = a.editor.evaluated_display().unwrap();
    assert_eq!(shown.selection.faces, on_stack.faces);
}

/// MSS-107: clicking the Base Mesh row is Edit Base Mesh; clicking an op
/// row leaves it.
#[test]
fn the_base_mesh_row_edits_the_base_mesh() {
    let (mut a, ctx, id) = stacked();
    let base = a.mesh_stack_tree.rects.last().unwrap().1.center();
    click(&mut a, &ctx, base);
    assert_eq!(a.editor.base_edit, Some(id));
    let top = a.mesh_stack_tree.rects[1].1.center();
    click(&mut a, &ctx, top);
    assert_eq!(a.editor.base_edit, None);
}

/// #2922: Item mode shows and picks the picked lower op's level too.
#[test]
fn item_mode_shows_selected_mesh_op() {
    let (mut a, _, id) = stacked();
    a.run(Command::Mode(Mode::Item));
    let cube = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    a.run(Command::MeshOpSelect(Some(OpRow {
        item: id,
        op: Some(cube),
    })));
    let shown = a.editor.evaluated_display().unwrap();
    assert_eq!(shown.item(id).unwrap().mesh.faces.len(), 6);
    assert_eq!(a.stack_ghost_mesh().unwrap().1.faces.len(), 12);
    assert!(a.pick_surface().visible_corners(id, 6).is_none());
}

/// MSS-102..104: the ghost shows while a lower op is picked, in the
/// Ghosted Mesh colour at the preference's opacity; Hide (the default)
/// draws nothing, and the header's Hide button is the Drawing Style.
#[test]
fn a_lower_op_ghosts_the_result() {
    use crate::viewport_preferences::{GHOST_OPACITY, GhostStyle};
    let (mut a, _, id) = stacked();
    a.run(Command::Mode(Mode::Polygon));
    assert_eq!(a.viewport_preferences.ghost_style, GhostStyle::Hide);
    assert!(a.stack_ghost_mesh().is_none(), "nothing picked");
    let cube = a.editor.scene.items[0].mesh_stack.as_ref().unwrap().ops[0].id;
    a.run(Command::MeshOpSelect(Some(OpRow {
        item: id,
        op: Some(cube),
    })));
    let (item, result) = a.stack_ghost_mesh().expect("the cube op is below the top");
    assert_eq!((item, result.faces.len()), (id, 12), "the full result");
    assert_eq!(
        crate::mesh_stack_ui::ghost_color(GHOST_OPACITY).a(),
        (0.14f32 * 255.).round() as u8
    );
    a.apply_ghost_toggles(id, (None, Some(false)));
    assert_eq!(a.viewport_preferences.ghost_style, GhostStyle::Shade);
    a.apply_ghost_toggles(id, (Some(false), None));
    assert!(a.stack_ghost_mesh().is_none(), "Ghosted view off");
}

/// Two cubes made by the stack, 4 apart, seen from the front in `mode`:
/// the mesh's own Base Mesh is empty.
fn two_made_cubes(mode: Mode) -> (Operandi, Context, u64) {
    let (mut a, ctx, id) = stacked();
    a.run(Command::MeshOpCreate("prim.cube.item".into()));
    let top = a
        .editor
        .scene
        .item(id)
        .unwrap()
        .mesh_stack
        .as_ref()
        .unwrap();
    let op = top.ops.last().unwrap().id;
    a.execute(&format!("item.channel cenX 4 item:op:{id}:{op}"));
    a.editor.mesh_stack.wait();
    a.camera.view = View::Front;
    a.camera.distance = 14.;
    a.run(Command::Mode(mode));
    a.run(Command::ClearSelection);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx, id)
}

fn picked_faces(a: &Operandi, id: u64) -> usize {
    a.editor.picked_components(id).faces.len()
}

/// MSS-30: double-clicking a point of the result selects its whole piece.
#[test]
fn double_clicking_a_point_on_the_result_selects_its_piece() {
    let (mut a, ctx, id) = two_made_cubes(Mode::Vertex);
    let shown = a.editor.evaluated_display().unwrap();
    let corner = shown.item(id).unwrap().mesh.vertices[0];
    let p = a.camera.project(corner, a.viewport_rect).unwrap().0;
    // MSH-20: until Q, clicks are the picked Cube's own drags.
    draw(&mut a, &ctx, SIZE, vec![key(Key::Q)]);
    for down in [true, false, true, false] {
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p)]);
        draw(&mut a, &ctx, SIZE, vec![pointer(p, down, Modifiers::NONE)]);
    }
    assert_eq!(
        a.editor.picked_components(id).vertices.len(),
        8,
        "{}",
        a.status
    );
    assert_eq!(a.status, "Select Connected: 8 selected Vertices");
}

/// MSS-30: Lasso Within Selection keeps the part of a selection on the
/// result that it encloses.
#[test]
fn lasso_within_selection_works_on_the_result() {
    let (mut a, _, id) = two_made_cubes(Mode::Polygon);
    a.run(Command::Selection(SelectionOperation::All));
    let all = picked_faces(&a, id);
    let r = a.viewport_rect;
    let middle = a.camera.project(glam::DVec3::new(2., 0., 0.), r).unwrap().0;
    let left = Rect::from_min_max(r.min, pos2(middle.x, r.max.y));
    let region = [
        left.left_top(),
        left.right_top(),
        left.right_bottom(),
        left.left_bottom(),
    ];
    a.run(Command::BeginSelection);
    a.finish_lasso_within(&region, true, r);
    let kept = picked_faces(&a, id);
    assert!(kept > 0 && kept < all, "{kept} of {all}: {}", a.status);
}

/// MSS-30: Coplanar Polygons starts from a polygon picked on the result,
/// and conditional commands count it.
#[test]
fn coplanar_polygons_starts_from_a_pick_on_the_result() {
    let (mut a, _, id) = two_made_cubes(Mode::Polygon);
    let hit = Component::Polygon(0);
    a.run(Command::Select {
        item: id,
        hit,
        replace: true,
        remove: false,
    });
    assert_eq!(a.selected_count(), 1);
    // The Cube below is triangulated: a side is two triangles.
    a.select_tool_line(
        crate::select_tools_ui::SelectDialogKind::CoplanarPolygons,
        "",
    );
    assert!(a.select_dialog.is_some(), "{}", a.status);
    assert_eq!(picked_faces(&a, id), 2, "{}", a.status);
}

/// MSS-30: with several polygons picked on the result, double-clicking one
/// of them expands them all to their pieces.
#[test]
fn double_clicking_a_picked_polygon_on_the_result_expands_them_all() {
    let (mut a, _, id) = two_made_cubes(Mode::Polygon);
    let last = {
        let shown = a.editor.evaluated_display().unwrap();
        shown.item(id).unwrap().mesh.faces.len() as u32 - 1
    };
    for face in [0, last] {
        let hit = Component::Polygon(face);
        a.run(Command::Select {
            item: id,
            hit,
            replace: face == 0,
            remove: false,
        });
    }
    a.remember_polygon_click_seeds();
    let seeds = a.take_polygon_click_seeds(id, 0).expect("both are seeds");
    a.run(Command::SelectPolygonIslands {
        seeds,
        uv_map: None,
    });
    assert_eq!(picked_faces(&a, id), last as usize + 1, "{}", a.status);
}

/// Steve Hill on #47: Shift+A frames the elements picked on the result.
#[test]
fn shift_a_frames_a_pick_on_the_result() {
    let (mut a, _, id) = two_made_cubes(Mode::Vertex);
    let corner = {
        let shown = a.editor.evaluated_display().unwrap();
        shown.item(id).unwrap().mesh.vertices[0]
    };
    a.run(Command::Select {
        item: id,
        hit: Component::Vertex(0),
        replace: true,
        remove: false,
    });
    a.frame_views(true);
    assert!(
        a.camera.target.distance(corner) < 1e-9,
        "{:?}",
        a.camera.target
    );
}
