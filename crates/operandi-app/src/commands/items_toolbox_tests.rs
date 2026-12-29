//! Every button of the Dynamic Toolbox's Items tools works with only items
//! selected in Items mode (Jason, 2026-12-24: some needed another mode).
use crate::form::command_form::{Control, FormRef};
use crate::tests::draw;
use crate::*;

const WINDOW: Vec2 = vec2(1440., 900.);

/// Each command line under `controls`, held lists included.
pub(super) fn lines(controls: &[Control]) -> Vec<String> {
    let mut out = Vec::new();
    for control in controls {
        out.extend(control.command.clone());
        if let Some(FormRef::Inline(form)) = &control.form {
            out.extend(lines(&form.controls));
        }
    }
    out
}

fn items_tools() -> Vec<String> {
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&crate::layouts_tests::data_root(), &ctx);
    a.load_palettes();
    lines(&a.forms.get("toolbox.items").expect("shipped").controls)
}

/// Two selected meshes in Items mode, the second picked last. The second
/// is two loose pieces under a locator, away from its center, turned and
/// scaled, with its pivot moved: every button has something to do.
fn two_items() -> (Operandi, u64, u64) {
    let mut a = Operandi::empty();
    a.execute("Cube New Unit");
    let first = a.editor.scene.selection.item.unwrap();
    a.execute("Sphere New Unit");
    let second = a.editor.scene.selection.item.unwrap();
    a.run(Command::Mode(Mode::Item));
    a.execute("transform.channel name:pos.X value:3");
    a.execute("transform.freeze all");
    a.execute("Cube Unit");
    a.execute("transform.channel name:pos.Z value:1");
    a.execute("transform.channel name:rot.Y value:0.5");
    a.execute("transform.channel name:scl.X value:2");
    a.execute("operandi.pivot.toBounds side:top");
    a.execute("Add Locator");
    let locator = a.editor.scene.selection.item.unwrap();
    a.run(Command::SelectItem(Some(second)));
    a.run(Command::ToggleItemSelection(locator));
    a.execute("operandi.rig.parent");
    a.run(Command::SelectItem(Some(first)));
    a.run(Command::ToggleItemSelection(second));
    assert_eq!(a.editor.scene.selection.mode, Mode::Item);
    assert_eq!(a.editor.scene.picked_items(), [first, second]);
    (a, first, second)
}

#[test]
fn every_items_tool_works_in_items_mode() {
    let lines = items_tools();
    assert!(lines.len() > 30, "{lines:?}");
    for line in lines {
        let (mut a, _, _) = two_items();
        let before = a.editor.scene.clone();
        a.last_failure = None;
        assert!(a.line_enabled(&line), "{line} is greyed");
        a.execute(&line);
        let tool = a.editor.session.has_active_task();
        assert!(a.last_failure.is_none(), "{line}: {}", a.status);
        assert!(
            tool || a.editor.scene != before,
            "{line} did nothing: {}",
            a.status
        );
        assert_eq!(a.editor.scene.selection.mode, Mode::Item, "{line}");
        draw(&mut a, &Context::default(), WINDOW, vec![]);
    }
}

/// The item picked last stays put and the others match it.
#[test]
fn match_changes_the_items_picked_before_the_last_one() {
    for (action, part) in [
        ("match_position", 0),
        ("match_rotation", 1),
        ("match_scale", 2),
        ("match", 3),
    ] {
        let (mut a, first, second) = two_items();
        let world = |a: &Operandi, id| a.editor.scene.world_matrix(id).unwrap();
        let target = world(&a, second);
        a.execute(&format!("item.drop action:{action}"));
        assert_eq!(world(&a, second), target, "{action}");
        let (scale, turn, place) = world(&a, first).to_scale_rotation_translation();
        let (scale2, turn2, place2) = target.to_scale_rotation_translation();
        let same = [
            place.distance(place2) < 1e-6,
            turn.angle_between(turn2) < 1e-6,
            scale.distance(scale2) < 1e-6,
        ];
        match part {
            3 => assert_eq!(same, [true; 3], "{action}"),
            _ => {
                let mut only = [false; 3];
                only[part] = true;
                assert_eq!(same, only, "{action}");
            }
        }
    }
}

/// Buttons whose result Items mode can't show say so.
#[test]
fn center_pivot_and_unmerge_say_what_happened() {
    let (mut a, _, _) = two_items();
    a.execute("operandi.center.toBounds side:bottom");
    assert!(a.status.starts_with("Center moved"), "{}", a.status);
    a.execute("operandi.center.toBounds side:bottom");
    assert_eq!(a.status, "The center is already there");
    a.execute("operandi.pivot.toBounds side:center");
    assert!(a.status.starts_with("Pivot moved"), "{}", a.status);
    a.execute("Cube New Unit");
    a.execute("Item Unmerge");
    assert!(a.status.contains("one connected piece"), "{}", a.status);
}
