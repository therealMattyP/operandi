//! Assign Bookmark and Use Bookmark in Work Plane Settings (GS-42e/42f).
use super::work_plane_bookmarks_ui::{assign_line, dialog_rows};
use crate::form::{Value, Values};
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::workplane_bookmarks::bookmark_names;

const SIZE: Vec2 = vec2(1400., 1000.);

fn names(a: &Operandi) -> Vec<String> {
    bookmark_names(&a.editor.scene.active().unwrap().mesh)
}

fn values(name: &str, mode: usize, to: &str) -> Values {
    let mut values = Values::defaults(&dialog_rows(vec![]));
    values.set("name", Value::Text(name.into()));
    values.set("mode", Value::Choice(mode));
    values.set("to", Value::Text(to.into()));
    values
}

#[test]
fn the_dialog_starts_empty_on_add_with_new_name_greyed() {
    let rows = dialog_rows(vec!["Roof".into()]);
    let start = Values::defaults(&rows);
    assert_eq!(start.text("name"), "");
    assert_eq!(start.choice("mode"), 0);
    assert!(rows.iter().all(|r| !r.remember), "fresh every time");
    let new_name = rows.iter().find(|r| r.key == "to").unwrap();
    for (mode, enabled) in [(0, false), (1, false), (2, true)] {
        assert_eq!(new_name.when.holds(&values("a", mode, "")), enabled);
    }
}

#[test]
fn the_dialog_runs_the_command_of_its_mode() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    let plane = a.editor.scene.workplane.clone();
    for (values, expected) in [
        (values("Roof \"A\" {1}", 0, ""), vec!["Roof \"A\" {1}"]),
        (values("Roof \"A\" {1}", 2, "Old lid"), vec!["Old lid"]),
        (values("Old lid", 1, ""), vec![]),
    ] {
        a.execute(&assign_line(&values).unwrap());
        assert_eq!(names(&a), expected, "{}", a.status);
    }
    assert_eq!(a.editor.scene.workplane, plane, "assigning moves no plane");
    assert!(assign_line(&values(" ", 0, "")).is_err());
    assert!(assign_line(&values("Roof", 2, "")).is_err());
}

#[test]
fn use_bookmark_aligns_and_undo_takes_it_back() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Polygon));
    a.editor.scene.selection.faces = vec![0].into();
    a.execute("operandi.workPlane.addBookmark name:Side");
    a.editor.scene.selection.faces = vec![].into();
    a.use_bookmark("Side".into());
    assert!(a.editor.scene.workplane.fixed, "{}", a.status);
    assert_eq!(a.editor.scene.selection.faces.as_ref(), [0]);
    a.execute("undo");
    assert!(!a.editor.scene.workplane.fixed);
}

/// The whole way by hand: the button opens the dialog, typing and Return
/// assign, and the name is in the list.
#[test]
fn assign_bookmark_by_hand() {
    let mut a = box_app();
    let ctx = Context::default();
    a.run(Command::Mode(Mode::Polygon));
    draw(&mut a, &ctx, SIZE, vec![]);
    a.open_assign_bookmark();
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    draw(&mut a, &ctx, SIZE, vec![Event::Text("Roof".into())]);
    for _ in 0..2 {
        for pressed in [true, false] {
            let key = Event::Key {
                key: Key::Enter,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Modifiers::NONE,
            };
            draw(&mut a, &ctx, SIZE, vec![key]);
        }
    }
    assert_eq!(names(&a), ["Roof"], "{}", a.status);
    assert!(a.work_plane_bookmarks.dialog.is_none());
    assert_eq!(a.usable_bookmarks(), ["Roof"]);
}
