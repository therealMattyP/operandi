//! Picking an image node's picture on the graph (#2728): what its field
//! shows, one undo step a pick, Cancel, a file that isn't a picture, and a
//! panel answered after the node or the scene went.
use super::super::material_canvas::tests::{app, frame, model, node, on_screen};
use super::super::material_values::{Edits, ValueEdit};
use crate::Operandi;
use crate::file_chooser::HeldAnswer;
use crate::node_canvas::model::BoxId;
use crate::node_canvas::value_cell::{CellKind, ValueCell};
use crate::nodes::material_rows::Field;
use crate::tests::pointer;
use eframe::egui::{Context, Event, Modifiers, vec2};
use operandi_core::nodes::graph_model::PortRef;
use operandi_core::nodes::graph_view::image_paths;
use std::path::PathBuf;

const IMAGE: &str = "free:Photo";

fn fixture(name: &str) -> PathBuf {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");
    PathBuf::from(root).join(name)
}

fn picture() -> PathBuf {
    fixture("viewport-image-textures/uv-grid.png")
}

/// The sample graph with an Image node wired in, and a file panel that
/// waits for its answer.
fn image_app() -> (Operandi, HeldAnswer) {
    let (mut app, id) = app();
    app.execute(&format!(
        "operandi.graph.add level:mtlx:{id} kind:free:image:color3 name:Photo"
    ));
    app.execute(&format!(
        "operandi.graph.connect level:mtlx:{id} from:{IMAGE}.out to:free:Mix.bg"
    ));
    let answer = HeldAnswer::default();
    app.held_panel = Some(answer.clone());
    (app, answer)
}

fn cell(app: &mut Operandi) -> ValueCell {
    model(app);
    let fields = app.graph_window.level.fields();
    let own = &fields[&BoxId::new(IMAGE)].values;
    match &own.iter().find(|(p, _)| p.port == "file").unwrap().1 {
        Field::Cell(c) => c.clone(),
        other => panic!("{other:?}"),
    }
}

fn browse(app: &mut Operandi) {
    let level = app.material_level().unwrap();
    let file = PortRef::parse(&format!("{IMAGE}.file")).unwrap();
    app.material_values_edit(&level, Edits::from([(file, ValueEdit::Browse)]));
    assert!(app.choosing.is_some(), "{}", app.status);
}

fn reply(app: &mut Operandi, answer: &HeldAnswer, with: Option<PathBuf>) {
    *answer.borrow_mut() = Some(with);
    app.poll_choice(&Context::default());
    assert!(app.choosing.is_none());
}

fn steps(app: &Operandi) -> usize {
    app.editor.history.undo.len()
}

#[test]
fn a_click_on_the_file_field_picks_the_picture_in_one_step() {
    let (mut app, answer) = image_app();
    let empty = cell(&mut app);
    assert_eq!(empty.text, "Choose…");
    assert_eq!(empty.kind, CellKind::File(String::new()));
    let ctx = Context::default();
    frame(&mut app, &ctx, vec![]);
    frame(&mut app, &ctx, vec![]);
    let m = model(&mut app);
    let corner = node(&m, IMAGE).page_rect().min;
    let middle = vec2((empty.span[0] + empty.span[1]) / 2., empty.y);
    let p = on_screen(&app, corner + middle);
    let before = steps(&app);
    frame(&mut app, &ctx, vec![Event::PointerMoved(p)]);
    frame(&mut app, &ctx, vec![pointer(p, true, Modifiers::NONE)]);
    frame(&mut app, &ctx, vec![pointer(p, false, Modifiers::NONE)]);
    assert!(app.choosing.is_some(), "the panel opened: {}", app.status);
    assert_eq!(steps(&app), before, "nothing changes until the answer");

    reply(&mut app, &answer, Some(picture()));
    let path = picture().to_string_lossy().into_owned();
    let picked = cell(&mut app);
    assert_eq!(picked.text, "uv-grid.png");
    assert_eq!(picked.kind, CellKind::File(path.clone()));
    assert_eq!(steps(&app), before + 1, "{}", app.status);
    // The 3D view loads it.
    assert!(image_paths(&app.editor.scene.shader_tree).contains(&path));

    app.execute("undo");
    assert_eq!(cell(&mut app), empty);
    app.execute("redo");
    assert_eq!(cell(&mut app), picked);
}

#[test]
fn another_picture_swaps_and_keeps_the_rest() {
    let (mut app, answer) = image_app();
    browse(&mut app);
    reply(&mut app, &answer, Some(picture()));
    browse(&mut app);
    reply(&mut app, &answer, Some(fixture("relief-stripes.png")));
    assert_eq!(cell(&mut app).text, "relief-stripes.png");
    let level = app.material_level().unwrap();
    let file = PortRef::parse(&format!("{IMAGE}.file")).unwrap();
    // How the picture's colours are stored is the node's own setting.
    let space = level.values[&file].colorspace.as_deref();
    assert_eq!(space, Some("srgb_texture"));
    assert!(level.graph.wires.iter().any(|w| w.from.node == file.node));
}

#[test]
fn cancel_or_a_file_that_isnt_a_picture_changes_nothing() {
    let (mut app, answer) = image_app();
    let (before, shown) = (steps(&app), cell(&mut app));
    for with in [None, Some(fixture("material-graph/painted-wood.mtlx"))] {
        browse(&mut app);
        reply(&mut app, &answer, with.clone());
        assert_eq!(steps(&app), before);
        assert_eq!(cell(&mut app), shown);
        if with.is_some() {
            assert!(app.status.contains("Can't read"), "{}", app.status);
        }
    }
}

#[test]
fn an_answer_after_the_node_or_the_scene_went_changes_nothing() {
    let (mut app, answer) = image_app();
    browse(&mut app);
    // The wire and the node.
    app.execute("undo");
    app.execute("undo");
    let before = steps(&app);
    reply(&mut app, &answer, Some(picture()));
    assert_eq!(steps(&app), before, "{}", app.status);
    assert!(image_paths(&app.editor.scene.shader_tree).is_empty());

    let (mut app, answer) = image_app();
    browse(&mut app);
    app.editor = operandi_core::Editor::default();
    reply(&mut app, &answer, Some(picture()));
    assert!(app.status.contains("scene changed"), "{}", app.status);
    assert_eq!(steps(&app), 0);
}
