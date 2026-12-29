//! Arrange on a Node Material's graph (NG-212).
use super::super::material_canvas::tests::{app, model, node};
use crate::Operandi;
use eframe::egui::Rect;

fn rects(app: &mut Operandi) -> Vec<(String, Rect)> {
    let boxes = model(app).boxes;
    boxes
        .iter()
        .map(|b| (b.id.0.clone(), b.page_rect()))
        .collect()
}

#[test]
fn ng212_every_node_goes_downstream_with_no_overlap_in_one_step() {
    let (mut app, _) = app();
    let before = rects(&mut app);
    let count = app.editor.history.undo.len();
    app.material_arrange();
    let m = model(&mut app);
    for w in &m.wires {
        let x = |id: &str| node(&m, id).page_rect();
        assert!(
            x(&w.from.node.0).right() < x(&w.to.node.0).left(),
            "{}",
            w.id
        );
    }
    let after = rects(&mut app);
    for (i, (a, ra)) in after.iter().enumerate() {
        for (b, rb) in &after[i + 1..] {
            assert!(!ra.intersects(*rb), "{a} on {b}");
        }
    }
    assert_eq!(app.editor.history.undo.len(), count + 1);
    assert_eq!(app.editor.history.undo.last().unwrap().label, "Arrange");
    // Again: they are where it puts them already.
    app.material_arrange();
    assert_eq!(app.editor.history.undo.len(), count + 1, "no empty step");
    app.execute("app.undo");
    assert_eq!(rects(&mut app), before);
}

#[test]
fn ng212_with_a_selection_only_those_move() {
    let (mut app, _) = app();
    let before = rects(&mut app);
    app.graph_window.level.shell.selected = ["free:Noise", "free:Mix"].map(String::from).into();
    app.material_arrange();
    let after = rects(&mut app);
    for ((key, was), (_, now)) in before.iter().zip(&after) {
        if !["free:Noise", "free:Mix"].contains(&key.as_str()) {
            assert_eq!(was, now, "{key} moved");
        }
    }
    assert_ne!(before, after);
}

#[test]
fn inside_a_group_its_two_ends_stay_either_side() {
    let (mut app, _) = app();
    app.material_go_in("group:Wear");
    app.material_arrange();
    let m = model(&mut app);
    let x = |key: &str| node(&m, key).rect[0];
    assert!(x("level:input") < x("free:Half") && x("free:Half") < x("level:output"));
}
