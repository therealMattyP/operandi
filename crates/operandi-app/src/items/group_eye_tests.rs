//! The Items-list eye hides children through their parent (GV-01..06,
//! 2026-11-10), clicked in the real list: with Auto Hide Child Items on
//! (the default) a parent's eye hides its subtree while the children keep
//! their own eyes, drawn faded; off, only the item. Ctrl+click is a plain
//! click. Alt+click isolates, a layer over the eyes (UIC-138).
use crate::items_tree::{EYE, ItemKey};
use crate::tests::{box_app, draw, draw_held, pointer};
use crate::tree_list::Cell;
use crate::*;
use eframe::egui::PointerButton;

const SIZE: Vec2 = vec2(1440., 900.);

/// A parent mesh (the box) with a child mesh under it: (app, ctx, parent,
/// child).
fn family() -> (Operandi, Context, u64, u64) {
    let mut a = box_app();
    let parent = a.editor.scene.active().unwrap().id;
    a.run(Command::NewMesh);
    let child = a.editor.scene.active().unwrap().id;
    a.run(Command::SetParent {
        item: child,
        parent: Some(parent),
        keep_position: false,
    });
    assert_eq!(item(&a, child).parent, Some(parent), "{}", a.status);
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    (a, ctx, parent, child)
}

fn item(a: &Operandi, id: u64) -> &operandi_core::Item {
    a.editor.scene.item(id).unwrap()
}

fn shown(a: &Operandi, id: u64) -> bool {
    a.editor.scene.shows(item(a, id))
}

fn eye_at(a: &Operandi, id: u64) -> Pos2 {
    let here = a.scenes.active_tab().id;
    a.items_tree.cells[&(ItemKey::Item(here, id), EYE)].center()
}

/// Click item `id`'s eye with `modifiers` held.
fn click_eye(a: &mut Operandi, ctx: &Context, id: u64, modifiers: Modifiers) {
    click_eye_with(a, ctx, id, modifiers, PointerButton::Primary);
}

fn click_eye_with(
    a: &mut Operandi,
    ctx: &Context,
    id: u64,
    modifiers: Modifiers,
    mouse: PointerButton,
) {
    let at = eye_at(a, id);
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: mouse,
        pressed,
        modifiers,
    };
    draw_held(a, ctx, SIZE, vec![Event::PointerMoved(at)], modifiers);
    draw_held(a, ctx, SIZE, vec![button(true), button(false)], modifiers);
    draw(a, ctx, SIZE, vec![]);
}

/// Drag down the eye column from `from`'s eye to `to`'s.
fn sweep(a: &mut Operandi, ctx: &Context, from: u64, to: u64) {
    let (p0, p1) = (eye_at(a, from), eye_at(a, to));
    draw(a, ctx, SIZE, vec![Event::PointerMoved(p0)]);
    draw(a, ctx, SIZE, vec![pointer(p0, true, Modifiers::NONE)]);
    for k in 1..=6 {
        let p = p0 + (p1 - p0) * (k as f32 / 6.);
        draw(a, ctx, SIZE, vec![Event::PointerMoved(p)]);
    }
    draw(a, ctx, SIZE, vec![pointer(p1, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}

/// Item `id`'s eye cell in the list: (on, dimmed).
fn eye_cell(a: &Operandi, id: u64) -> (bool, bool) {
    let here = a.scenes.active_tab().id;
    let row = a
        .item_rows()
        .into_iter()
        .find(|r| r.key == ItemKey::Item(here, id))
        .expect("a row");
    match &row.cells[EYE] {
        Cell::Toggle { on, dimmed, .. } => (*on, *dimmed),
        _ => panic!("no eye"),
    }
}

#[test]
fn gv01_02_05_a_parent_eye_hides_and_shows_its_children() {
    let (mut a, ctx, parent, child) = family();
    assert!(a.mesh_items_preferences.auto_hide_children, "on by default");
    let steps = a.editor.history.undo.len();
    click_eye(&mut a, &ctx, parent, Modifiers::NONE);
    assert!(!shown(&a, parent) && !shown(&a, child), "{}", a.status);
    assert!(item(&a, child).visible, "the child keeps its own eye");
    assert_eq!(eye_cell(&a, child), (true, true), "drawn faded (GV-05)");
    assert_eq!(eye_cell(&a, parent), (false, false));
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
    click_eye(&mut a, &ctx, parent, Modifiers::NONE);
    assert!(shown(&a, parent) && shown(&a, child), "both come back");
    assert_eq!(eye_cell(&a, child), (true, false));
}

#[test]
fn gv02_a_child_hidden_on_its_own_stays_hidden() {
    let (mut a, ctx, parent, child) = family();
    click_eye(&mut a, &ctx, child, Modifiers::NONE);
    assert!(!shown(&a, child) && shown(&a, parent));
    click_eye(&mut a, &ctx, parent, Modifiers::NONE);
    click_eye(&mut a, &ctx, parent, Modifiers::NONE);
    assert!(shown(&a, parent));
    assert!(!shown(&a, child), "still hidden on its own");
}

#[test]
fn gv03_with_the_preference_off_only_the_item_hides() {
    let (mut a, ctx, parent, child) = family();
    a.mesh_items_preferences.auto_hide_children = false;
    click_eye(&mut a, &ctx, parent, Modifiers::NONE);
    assert!(!shown(&a, parent), "{}", a.status);
    assert!(shown(&a, child), "the child stays visible");
    assert_eq!(eye_cell(&a, child), (true, false));
}

#[test]
fn gv04_ctrl_and_cmd_click_are_a_plain_click() {
    let (mut a, ctx, parent, child) = family();
    click_eye(&mut a, &ctx, parent, Modifiers::CTRL);
    assert!(!shown(&a, parent) && !shown(&a, child), "{}", a.status);
    assert!(item(&a, child).visible);
    click_eye(&mut a, &ctx, parent, Modifiers::COMMAND);
    assert!(shown(&a, parent) && shown(&a, child));
}

#[test]
fn gv06_a_group_locator_works_like_any_parent() {
    let (mut a, ctx, _, child) = family();
    a.run(Command::SelectItems(vec![child]));
    a.run(Command::ParentToGroupLocator);
    let group = a
        .editor
        .scene
        .items
        .iter()
        .find(|i| i.is_group_locator())
        .expect("a Group Locator")
        .id;
    draw(&mut a, &ctx, SIZE, vec![]);
    click_eye(&mut a, &ctx, group, Modifiers::NONE);
    assert!(!shown(&a, group) && !shown(&a, child), "{}", a.status);
    assert!(item(&a, child).visible);
}

/// Whether item `id` draws in 3D views: its eye shows it and nothing hides
/// it there (Display settings, a parent's eye, the isolate).
fn drawn(a: &Operandi, id: u64) -> bool {
    shown(a, id) && !a.editor.scene.is_display_hidden(id)
}

/// The family plus two loose meshes: (app, ctx, parent, child, one, two).
fn family_and_two() -> (Operandi, Context, u64, u64, u64, u64) {
    let (mut a, ctx, parent, child) = family();
    a.run(Command::NewMesh);
    let one = a.editor.scene.active().unwrap().id;
    a.run(Command::NewMesh);
    let two = a.editor.scene.active().unwrap().id;
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx, parent, child, one, two)
}

/// UIC-138 (as Modo does it, observed 2026-12-22): Alt+click on a selected
/// item's eye isolates the selection, each with its subtree, as a layer
/// over the eyes: no eye changes and there's no undo step. Shift+click
/// adds an item and takes it out again. Alt+click ends it, and every item
/// shows as its eye says, the one hidden before it stays hidden.
#[test]
fn isolate_shows_the_selection_over_the_eyes_and_ends_where_it_began() {
    let (mut a, ctx, parent, child, one, two) = family_and_two();
    a.run(Command::NewMesh);
    let extra = a.editor.scene.active().unwrap().id;
    draw(&mut a, &ctx, SIZE, vec![]);
    click_eye(&mut a, &ctx, two, Modifiers::NONE);
    assert!(!drawn(&a, two), "hidden by its own eye first");
    a.editor.scene.selection.item = Some(parent);
    a.editor.scene.selection.also = [one].into();
    draw(&mut a, &ctx, SIZE, vec![]);
    let steps = a.editor.history.undo.len();
    let eyes: Vec<bool> = a.editor.scene.items.iter().map(|i| i.visible).collect();
    let rest = [extra];

    click_eye(&mut a, &ctx, parent, Modifiers::ALT);
    assert!(
        drawn(&a, parent) && drawn(&a, child) && drawn(&a, one),
        "{}",
        a.status
    );
    assert!(
        rest.iter().all(|&id| !drawn(&a, id)),
        "the rest is isolated out"
    );
    assert!(
        rest.iter().all(|&id| eye_cell(&a, id) == (true, true)),
        "eye on, faded"
    );
    assert_eq!(eye_cell(&a, parent), (true, false));
    let now: Vec<bool> = a.editor.scene.items.iter().map(|i| i.visible).collect();
    assert_eq!(now, eyes, "no eye changes");
    assert_eq!(a.editor.history.undo.len(), steps, "not an undo step");

    // Shift+click adds an item, and takes it out again.
    click_eye(&mut a, &ctx, extra, Modifiers::SHIFT);
    assert!(drawn(&a, extra), "{}", a.status);
    click_eye(&mut a, &ctx, extra, Modifiers::SHIFT);
    assert!(!drawn(&a, extra));
    // A plain click shows the hidden item by its eye, but it stays outside
    // the isolate until it's added.
    click_eye(&mut a, &ctx, two, Modifiers::NONE);
    assert!(item(&a, two).visible && !drawn(&a, two));
    click_eye(&mut a, &ctx, two, Modifiers::NONE);
    assert!(!item(&a, two).visible);

    // Alt+click on any eye ends it: back to what the eyes say.
    click_eye(&mut a, &ctx, extra, Modifiers::ALT);
    assert!(a.isolate.is_none(), "{}", a.status);
    assert!(drawn(&a, parent) && drawn(&a, child) && drawn(&a, one) && drawn(&a, extra));
    assert!(!drawn(&a, two), "hidden by its eye before, hidden after");
    assert_eq!(eye_cell(&a, extra), (true, false));
}

/// Alt+click on an item outside the selection isolates that item alone; an
/// isolated item a hidden parent's eye hides stays hidden (the isolate only
/// ever hides).
#[test]
fn isolate_of_an_unselected_item_takes_it_alone_and_never_shows_what_eyes_hide() {
    let (mut a, ctx, parent, child, one, two) = family_and_two();
    a.editor.scene.selection.item = Some(one);
    a.editor.scene.selection.also = [two].into();
    draw(&mut a, &ctx, SIZE, vec![]);
    click_eye(&mut a, &ctx, child, Modifiers::ALT);
    assert!(drawn(&a, child), "{}", a.status);
    assert!(!drawn(&a, parent) && !drawn(&a, one) && !drawn(&a, two));
    click_eye(&mut a, &ctx, child, Modifiers::ALT);
    click_eye(&mut a, &ctx, parent, Modifiers::NONE);
    assert!(!drawn(&a, child), "hidden by its parent's eye");
    click_eye(&mut a, &ctx, child, Modifiers::ALT);
    assert!(!drawn(&a, child) && !drawn(&a, one));
}

/// The view and clicks follow an isolate as it goes on and off, with
/// nothing else changing: what they keep between frames is made anew.
#[test]
fn isolate_updates_the_view_and_clicks_at_once() {
    let (mut a, ctx, cube, _, other, _) = family_and_two();
    a.force_resident = true;
    let seen = |a: &mut Operandi| {
        draw(a, &ctx, SIZE, vec![]);
        let through = (DVec3::new(0.3, 9., 0.2), DVec3::new(0.3, -9., 0.2));
        let hits = a.pick_surface().segment_hits(through.0, through.1);
        (
            a.resident_cache.orbit_items.resident.contains(&cube),
            hits.iter().any(|&(id, ..)| id == cube),
        )
    };
    assert_eq!(seen(&mut a), (true, true));
    click_eye(&mut a, &ctx, other, Modifiers::ALT);
    assert_eq!(seen(&mut a), (false, false), "{}", a.status);
    click_eye(&mut a, &ctx, other, Modifiers::ALT);
    assert_eq!(seen(&mut a), (true, true), "{}", a.status);
}

#[test]
fn an_eye_sweep_follows_the_preference() {
    for auto_hide in [true, false] {
        let (mut a, ctx, parent, child) = family();
        a.mesh_items_preferences.auto_hide_children = auto_hide;
        let steps = a.editor.history.undo.len();
        sweep(&mut a, &ctx, parent, child);
        assert!(!shown(&a, parent) && !shown(&a, child), "{}", a.status);
        assert_eq!(item(&a, parent).hides_children, auto_hide);
        assert_eq!(a.editor.history.undo.len(), steps + 1);
    }
}

/// GitHub #535 follow-up (astnll): an eye sweep held past the bottom of
/// the list scrolls it, like a row drag does, and the rows it scrolls in
/// join the sweep.
#[test]
fn an_eye_sweep_past_the_list_bottom_scrolls_and_takes_every_row() {
    let mut a = box_app();
    for _ in 0..80 {
        a.run(Command::NewMesh);
    }
    let ctx = Context::default();
    theme::install(&ctx);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let ids: Vec<u64> = a.editor.scene.items.iter().map(|i| i.id).collect();
    let by_height = |a: &Operandi| {
        let mut v: Vec<(f32, u64)> = ids.iter().map(|&id| (eye_at(a, id).y, id)).collect();
        v.sort_by(|p, q| p.0.total_cmp(&q.0));
        v
    };
    let (top, last) = {
        let v = by_height(&a);
        (v[0].1, v[v.len() - 1].1)
    };
    assert!(
        eye_at(&a, last).y > SIZE.y,
        "the list must be longer than the window"
    );
    let steps = a.editor.history.undo.len();
    let p0 = eye_at(&a, top);
    let below = pos2(p0.x, SIZE.y - 2.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(p0)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(p0, true, Modifiers::NONE)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(p0 + vec2(0., 6.))],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(below)]);
    // Hold there while the list scrolls to its end.
    for _ in 0..400 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(eye_at(&a, last).y < SIZE.y, "the list scrolled to its end");
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(below, false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let still_shown: Vec<u64> = ids.iter().copied().filter(|&id| shown(&a, id)).collect();
    assert!(still_shown.is_empty(), "{still_shown:?} {}", a.status);
    assert_eq!(a.editor.history.undo.len(), steps + 1, "one undo step");
}

#[test]
fn an_automatic_card_memory_box_paints_a_red_open_eye_and_plain_click_loads_it() {
    let (mut app, ctx, parent, _) = family();
    let before = app.editor.scene.clone();
    app.gpu_memory.stand_ins.insert(parent);
    let output = draw(&mut app, &ctx, SIZE, vec![]);
    let eye = eye_at(&app, parent);
    let red_mesh = ctx
        .tessellate(output.shapes, output.pixels_per_point)
        .into_iter()
        .any(|primitive| match primitive.primitive {
            egui::epaint::Primitive::Mesh(mesh) => mesh
                .vertices
                .iter()
                .any(|v| v.color == theme::error() && v.pos.distance(eye) < 16.),
            _ => false,
        });
    assert!(red_mesh, "the eye cell paints the theme's error tint");
    assert_eq!(
        app.gpu_memory.unload_eye_tip(parent, true),
        Some("Not drawn in viewport to save graphics memory; still renders")
    );
    assert_eq!(app.gpu_memory.unload_eye_tip(parent, false), None);
    click_eye(&mut app, &ctx, parent, Modifiers::NONE);
    assert!(!app.gpu_memory.unloaded(parent));
    assert!(app.editor.scene == before);
}

#[test]
fn middle_click_unloads_and_either_button_loads_the_mesh_again() {
    let (mut app, ctx, _, child) = family();
    let before = app.editor.scene.clone();
    let steps = app.editor.history.undo.len();
    let middle = |app: &mut Operandi| {
        click_eye_with(app, &ctx, child, Modifiers::NONE, PointerButton::Middle);
    };
    middle(&mut app);
    assert!(
        app.gpu_memory.manual_unloads.contains(&child),
        "{}",
        app.status
    );
    assert_eq!(
        app.gpu_memory.unload_eye_tip(child, true),
        Some(
            "Not drawn in viewport to save graphics memory; still renders. Middle-click to load again"
        )
    );
    middle(&mut app);
    assert!(!app.gpu_memory.unloaded(child));
    middle(&mut app);
    click_eye(&mut app, &ctx, child, Modifiers::NONE);
    assert!(!app.gpu_memory.unloaded(child));
    assert!(app.editor.scene == before);
    assert_eq!(app.editor.history.undo.len(), steps);
}

#[test]
fn collapsed_group_highlights_selected_child() {
    use crate::tree_list::Selected;

    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    let child = a.editor.scene.active().unwrap().id;
    a.run(Command::ParentToGroupLocator);
    let group = item(&a, child).parent.unwrap();
    a.collapsed_items.insert(group);
    a.run(Command::SelectItems(vec![child]));
    let key = ItemKey::Item(a.scenes.active_tab().id, group);
    let lit = |app: &Operandi| {
        let rows = app.item_rows();
        let row = rows.iter().find(|row| row.key == key).unwrap();
        // Selected rows are what a drag takes along: never the group.
        assert_eq!(row.selected, Selected::No);
        row.ancestor_highlight
    };
    assert!(lit(&a));
    a.collapsed_items.remove(&group);
    assert!(!lit(&a));
    a.collapsed_items.insert(group);
    a.run(Command::SelectItems(vec![]));
    assert!(!lit(&a));
}
