//! The Dynamic Toolbox's item primitives (Jason, 2026-12-24): a click picks
//! the ordinary draggable tool, and the drag makes a new item.
use crate::form::command_form::FormRef;
use crate::tests::{draw, pointer};
use crate::*;
use operandi_core::NewItemPrimitive;

const WINDOW: Vec2 = vec2(1440., 900.);

fn line(shape: NewItemPrimitive) -> String {
    format!(
        "{} shape:{}",
        super::new_item_primitives::COMMAND,
        shape.label().to_lowercase()
    )
}

fn lit(a: &Operandi, line: &str) -> bool {
    a.line_state(line).expect("a command").on
}

/// An app in Item mode with one selected mesh, looked at from above.
fn item_app() -> (Operandi, Context, u64) {
    let mut a = Operandi::empty();
    a.execute("Cube New Unit");
    a.run(Command::Mode(Mode::Item));
    a.camera.view = View::Top;
    let ctx = Context::default();
    for _ in 0..2 {
        draw(&mut a, &ctx, WINDOW, vec![]);
    }
    let id = a.editor.scene.selection.item.unwrap();
    (a, ctx, id)
}

/// Click, drag in the view, click again: a new selected item with the
/// drawn size, and the mesh that was selected is as it was.
#[test]
fn a_drag_in_item_mode_draws_a_new_item() {
    let (mut a, ctx, old) = item_app();
    let before = a.editor.scene.item(old).unwrap().mesh.clone();
    let cube = line(NewItemPrimitive::Cube);
    a.execute(&cube);
    assert!(lit(&a, &cube), "{}", a.status);
    assert!(!lit(&a, &line(NewItemPrimitive::Sphere)));
    draw(&mut a, &ctx, WINDOW, vec![]);
    let r = a.viewport_rect;
    let from = a.camera.project(DVec3::ZERO, r).unwrap().0;
    let to = a.camera.project(DVec3::new(2., 0., 3.), r).unwrap().0;
    let drag = vec![
        pointer(from, true, Modifiers::NONE),
        Event::PointerMoved(to),
        pointer(to, false, Modifiers::NONE),
    ];
    draw(&mut a, &ctx, WINDOW, drag);
    let size = a.editor.session.live.as_ref().unwrap().params.size;
    assert!((size - DVec3::new(2., 0., 3.)).length() < 1e-5, "{size:?}");
    a.execute(&cube);
    assert!(!lit(&a, &cube) && !a.editor.session.has_active_task());
    let new = a.editor.scene.selection.item.unwrap();
    assert_ne!(new, old);
    let item = a.editor.scene.item(new).unwrap();
    assert_eq!(item.name, "Cube");
    assert!(!item.mesh.faces.is_empty());
    assert_eq!(a.editor.scene.item(old).unwrap().mesh, before);
    assert_eq!(a.editor.scene.selection.mode, Mode::Item);
}

/// Every shape has its button in the Items tools, and its line works.
#[test]
fn every_item_primitive_has_a_working_button() {
    let forms = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut with_forms = crate::layouts_tests::launch(&forms, &ctx);
    with_forms.load_palettes();
    let form = with_forms.forms.get("toolbox.items").expect("shipped");
    let lines: Vec<&str> = form
        .controls
        .iter()
        .filter_map(|c| match &c.form {
            Some(FormRef::Inline(row)) => Some(row.controls.iter()),
            _ => None,
        })
        .flatten()
        .filter_map(|c| c.command.as_deref())
        .collect();
    for shape in NewItemPrimitive::ALL {
        let line = line(shape);
        assert!(lines.contains(&line.as_str()), "no {line} in {lines:?}");
        let (mut a, _, _) = item_app();
        a.execute(&line);
        assert!(lit(&a, &line), "{line}: {}", a.status);
        assert!(a.editor.draws_in_new_item(shape));
    }
}
