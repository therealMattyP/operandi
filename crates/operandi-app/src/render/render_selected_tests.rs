//! Render Selected and Render Visible: which meshes reach the renderer.
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::item_list::AddItemKind;
use std::sync::Mutex;

/// The item ids of the meshes the last stand-in render got.
static SHOWN: Mutex<Vec<u64>> = Mutex::new(Vec::new());
/// One render at a time: `SHOWN` is shared.
static TURN: Mutex<()> = Mutex::new(());

/// Two boxes, the second selected. Returns their ids.
fn two_boxes() -> (Operandi, egui::Context, u64, u64) {
    let mut a = box_app();
    a.camera.view = crate::camera::View::Perspective;
    let ctx = egui::Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, Vec2::new(800., 600.), vec![]);
    }
    let first = a.editor.scene.selected_items()[0];
    a.execute("Items");
    a.execute("Duplicate Item");
    assert_eq!(
        a.editor.scene.items.iter().filter(|i| i.is_mesh()).count(),
        2,
        "{}",
        a.status
    );
    let second = a.editor.scene.selected_items()[0];
    assert_ne!(first, second);
    let folder = std::env::temp_dir().join(format!("operandi-only-{}", std::process::id()));
    a.render.set_renderer(
        |meshes, _, _, _| {
            *SHOWN.lock().unwrap() = meshes.iter().map(|m| m.item_id).collect();
            Err("looked at the meshes".into())
        },
        folder,
    );
    (a, ctx, first, second)
}

fn hide(a: &mut Operandi, id: u64) {
    let items = &mut a.editor.scene.items;
    items.iter_mut().find(|i| i.id == id).unwrap().visible = false;
}

/// Runs `line` and returns the items the render showed, once each.
fn shown(a: &mut Operandi, ctx: &egui::Context, line: &str) -> Vec<u64> {
    SHOWN.lock().unwrap().clear();
    a.execute(line);
    assert!(a.render.busy(), "{line}: {}", a.status);
    while a.render.busy() {
        std::thread::sleep(std::time::Duration::from_millis(5));
        a.poll_render(ctx);
    }
    let mut ids = SHOWN.lock().unwrap().clone();
    ids.sort_unstable();
    ids.dedup();
    ids
}

#[test]
fn render_selected_shows_only_the_selected_meshes() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, first, second) = two_boxes();
    let before = a.editor.scene.clone();
    assert_eq!(shown(&mut a, &ctx, "Render Selected"), [second]);
    // It held for that render only, and the scene is as it was.
    assert_eq!(shown(&mut a, &ctx, "Render Visible"), [first, second]);
    assert_eq!(shown(&mut a, &ctx, "render"), [first, second]);
    assert!(a.editor.scene == before);
}

#[test]
fn render_selected_shows_a_hidden_mesh_and_render_visible_does_not() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, first, second) = two_boxes();
    hide(&mut a, first);
    a.run(Command::SelectItems(vec![first]));
    assert_eq!(shown(&mut a, &ctx, "Render Selected"), [first]);
    assert_eq!(shown(&mut a, &ctx, "Render Visible"), [second]);
}

#[test]
fn a_selected_parent_does_not_bring_its_children() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, first, second) = two_boxes();
    a.run(Command::SelectItems(vec![first, second]));
    a.execute("Parent");
    assert_eq!(a.editor.scene.item(second).unwrap().parent, Some(first));
    a.run(Command::SelectItems(vec![first]));
    assert_eq!(shown(&mut a, &ctx, "Render Selected"), [first]);
}

/// With nothing to show selected the environment still renders.
#[test]
fn render_selected_with_no_mesh_selected_still_renders() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, ..) = two_boxes();
    a.run(Command::AddItem(AddItemKind::Locator));
    assert_eq!(shown(&mut a, &ctx, "Render Selected"), [0u64; 0]);
}

/// A selected Replicator brings its copies, hidden or not, without the
/// source; the source alone comes without copies.
#[test]
fn a_selected_replicator_brings_its_copies_and_not_the_source() {
    let _turn = TURN.lock().unwrap_or_else(|e| e.into_inner());
    let (mut a, ctx, source, points) = two_boxes();
    a.run(Command::AddItem(AddItemKind::Replicator));
    let rep = a.editor.scene.selected_items()[0];
    let items = &mut a.editor.scene.items;
    let settings = items.iter_mut().find(|i| i.id == rep).unwrap();
    let settings = settings.replicator.as_deref_mut().expect("a replicator");
    settings.prototype = source;
    settings.point_source = points;
    let from = |ids: &[u64]| -> Vec<Option<u64>> {
        ids.iter()
            .map(|id| operandi_core::replicator::copy_replicator(*id))
            .collect()
    };
    for hidden in [false, true] {
        if hidden {
            for id in [rep, source, points] {
                hide(&mut a, id);
            }
        }
        a.run(Command::SelectItems(vec![rep]));
        let copies = shown(&mut a, &ctx, "Render Selected");
        assert_eq!(from(&copies), vec![Some(rep); 8], "hidden: {hidden}");
        a.run(Command::SelectItems(vec![source]));
        assert_eq!(shown(&mut a, &ctx, "Render Selected"), [source]);
        a.run(Command::SelectItems(vec![rep, source]));
        let both = shown(&mut a, &ctx, "Render Selected");
        assert_eq!(both.len(), 9);
        assert!(both.contains(&source));
    }
}
