//! MN-06: number field gaps. Detents while dragging (UIC-54), the link
//! button on Item Transform's X/Y/Z groups (UIC-56), Enter with modifiers
//! (UIC-57) and click-to-step on every field (MN-06.4).
use crate::link_mode::LinkMode;
use crate::tests::{box_app, draw, draw_held, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 900.);

fn settle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..2 {
        draw(a, ctx, SIZE, vec![]);
    }
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2, modifiers: Modifiers) {
    draw_held(a, ctx, SIZE, vec![Event::PointerMoved(at)], modifiers);
    draw_held(a, ctx, SIZE, vec![pointer(at, true, modifiers)], modifiers);
    draw_held(a, ctx, SIZE, vec![pointer(at, false, modifiers)], modifiers);
    draw(a, ctx, SIZE, vec![]);
}

/// Tool Properties field `key`'s mini-slider arrows (UIC-53).
fn arrows(a: &Operandi, key: &str) -> Rect {
    crate::tests::arrows_rect(a, key)
}

fn moving() -> Operandi {
    let mut a = box_app();
    a.editor.scene.selection.mode = Mode::Polygon;
    a.editor.scene.selection.faces = vec![5].into();
    a.activate(Tool::Move);
    a
}

#[test]
fn clicking_a_distance_fields_arrows_steps_ten_drag_steps() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = moving();
    settle(&mut a, &ctx);
    let r = arrows(&a, "delta1");
    let right = pos2(r.right() - 2., r.center().y);
    let left = pos2(r.left() + 2., r.center().y);
    click(&mut a, &ctx, right, Modifiers::NONE);
    assert_eq!(a.fields["delta1"], workspace::number_text(0.1, " m"));
    click(&mut a, &ctx, right, Modifiers::SHIFT);
    assert_eq!(a.fields["delta1"], workspace::number_text(1.1, " m"));
    click(&mut a, &ctx, left, Modifiers::NONE);
    assert_eq!(a.fields["delta1"], workspace::number_text(1.0, " m"));
}

#[test]
fn click_amounts_follow_the_field_kind() {
    use scrub::{Kind, click_amount};
    let none = Modifiers::NONE;
    assert_eq!(click_amount(Kind::Distance, none, true), 0.1);
    assert_eq!(click_amount(Kind::Angle, none, true), 5.);
    assert_eq!(click_amount(Kind::Percent, none, false), -5.);
    assert_eq!(click_amount(Kind::Scalar, none, true), 0.1);
    assert_eq!(click_amount(Kind::Count, none, true), 1.);
    assert_eq!(click_amount(Kind::Count, Modifiers::SHIFT, false), -10.);
}

#[test]
fn dragging_past_one_metre_pauses_there() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = moving();
    settle(&mut a, &ctx);
    let r = arrows(&a, "delta1");
    let at = r.center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    // Start the drag with no net change, free of the 0 detent.
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(at + vec2(20., 0.))],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    a.scrub.as_mut().unwrap().held = None;
    let mut x = 0.;
    let mut seen = Vec::new();
    // 1 cm per point: 1 m is a strong stop at 100 points.
    for _ in 0..27 {
        x += 4.;
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at + vec2(x, 0.))],
        );
        seen.push(a.fields["delta1"].clone());
    }
    let one = workspace::number_text(1., " m");
    let held = seen.iter().filter(|t| **t == one).count();
    assert!(held >= 2, "1 m held over several frames: {seen:?}");
    // 108 points of travel, 8 of them held: 1 m.
    assert_eq!(seen.last().unwrap(), &one, "{seen:?}");
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at + vec2(x, 0.), false, Modifiers::NONE)],
    );
}

/// Item Transform with one box selected.
fn item_app() -> (Operandi, Context, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.selection.item.unwrap();
    let ctx = Context::default();
    theme::install(&ctx);
    settle(&mut a, &ctx);
    (a, ctx, id)
}

fn position(a: &Operandi, id: u64) -> DVec3 {
    a.editor.scene.item(id).unwrap().transform.translation
}

/// Types `text` into Position `axis` and confirms with Enter and
/// `modifiers` held.
fn type_position(a: &mut Operandi, ctx: &Context, axis: usize, text: &str, modifiers: Modifiers) {
    let key_name = format!("translation{axis}");
    let field = a.field_rects[&format!("item-{key_name}")].center();
    click(a, ctx, field, Modifiers::NONE);
    a.item_fields.insert(key_name, text.into());
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    draw_held(a, ctx, SIZE, vec![enter], modifiers);
    settle(a, ctx);
}

#[test]
fn the_link_button_cycles_and_copy_sets_every_axis() {
    let (mut a, ctx, id) = item_app();
    let link = a.field_rects["item-translation-link"].center();
    let mode = |a: &Operandi| a.link_modes.get("translation").copied().unwrap_or_default();
    assert_eq!(mode(&a), LinkMode::Independent);
    let mut seen = vec![];
    for _ in 0..4 {
        click(&mut a, &ctx, link, Modifiers::NONE);
        seen.push(mode(&a));
    }
    assert_eq!(
        seen,
        [
            LinkMode::Copy,
            LinkMode::Proportional,
            LinkMode::Relative,
            LinkMode::Independent
        ]
    );
    type_position(&mut a, &ctx, 1, "2", Modifiers::NONE);
    assert_eq!(position(&a, id), DVec3::new(0., 2., 0.), "{}", a.status);
    click(&mut a, &ctx, link, Modifiers::NONE);
    assert_eq!(mode(&a), LinkMode::Copy);
    type_position(&mut a, &ctx, 0, "3", Modifiers::NONE);
    assert_eq!(position(&a, id), DVec3::splat(3.), "{}", a.status);
    // One undo step for the whole group.
    a.run(Command::Undo);
    assert_eq!(position(&a, id), DVec3::new(0., 2., 0.));
}

#[test]
fn enter_with_modifiers_picks_the_mode_for_one_entry() {
    let (mut a, ctx, id) = item_app();
    type_position(&mut a, &ctx, 1, "2", Modifiers::NONE);
    type_position(&mut a, &ctx, 2, "4", Modifiers::NONE);
    assert_eq!(position(&a, id), DVec3::new(0., 2., 4.));
    // Alt+Enter: Relative, +1 on every axis.
    type_position(&mut a, &ctx, 1, "3", Modifiers::ALT);
    assert_eq!(position(&a, id), DVec3::new(1., 3., 5.), "{}", a.status);
    // Ctrl+Enter (Cmd on a Mac): Proportional, ×2.
    type_position(&mut a, &ctx, 1, "6", Modifiers::COMMAND);
    assert_eq!(position(&a, id), DVec3::new(2., 6., 10.), "{}", a.status);
    // Ctrl+Alt+Enter: Copy.
    type_position(&mut a, &ctx, 0, "7", Modifiers::COMMAND | Modifiers::ALT);
    assert_eq!(position(&a, id), DVec3::splat(7.), "{}", a.status);
    // The button kept its own mode.
    assert_eq!(
        a.link_modes.get("translation").copied().unwrap_or_default(),
        LinkMode::Independent
    );
    // Plain Enter is the button's mode again.
    type_position(&mut a, &ctx, 0, "1", Modifiers::NONE);
    assert_eq!(position(&a, id), DVec3::new(1., 7., 7.));
}

#[test]
fn a_linked_drag_moves_every_axis() {
    let (mut a, ctx, id) = item_app();
    a.link_modes
        .insert("translation".into(), LinkMode::Relative);
    settle(&mut a, &ctx);
    let at = a.field_rects["item-translation0-arrows"].center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    for dx in [10., 20., 30., 40.] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at + vec2(dx, 0.))],
        );
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at + vec2(40., 0.), false, Modifiers::NONE)],
    );
    let p = position(&a, id);
    assert!(p.x > 0.1, "{p}");
    assert!((p.y - p.x).abs() < 1e-9 && (p.z - p.x).abs() < 1e-9, "{p}");
}

/// The centre of polygon 5, the one `moving` selects.
fn face_centre(a: &Operandi) -> DVec3 {
    let item = a.editor.scene.active().unwrap();
    item.mesh.faces[5]
        .vertices
        .iter()
        .map(|&v| item.mesh.vertices[v as usize])
        .sum::<DVec3>()
        / 4.
}

/// #218: with "same value" on, typing Move's X offset and pressing Enter
/// moves the selection that far on every axis, not just the fields.
#[test]
fn a_linked_typed_move_offset_moves_every_axis() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = moving();
    settle(&mut a, &ctx);
    let before = face_centre(&a);
    a.link_modes.insert("delta".into(), LinkMode::Copy);
    settle(&mut a, &ctx);
    let field = a.field_rects["delta0"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    a.fields.insert("delta0".into(), "1".into());
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![enter]);
    settle(&mut a, &ctx);
    let moved = face_centre(&a) - before;
    assert!(
        (moved - DVec3::ONE).length() < 1e-9,
        "moved {moved}, fields {:?} {:?} {:?}, status {}",
        a.fields.get("delta0"),
        a.fields.get("delta1"),
        a.fields.get("delta2"),
        a.status
    );
}

/// #218: with "same value" on, dragging Move's X offset arrows carries the
/// value to Y and Z too, live, and the selection follows on every axis.
#[test]
fn a_linked_move_offset_drag_moves_every_axis() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = moving();
    settle(&mut a, &ctx);
    let before = face_centre(&a);
    a.link_modes.insert("delta".into(), LinkMode::Copy);
    settle(&mut a, &ctx);
    let at = arrows(&a, "delta0").center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(at + vec2(20., 0.))],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    a.scrub.as_mut().unwrap().held = None;
    for dx in [10., 20., 30., 40.] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at + vec2(dx, 0.))],
        );
    }
    // Mid-drag: every row shows the dragged value, and the preview moved.
    assert_eq!(a.fields["delta1"], a.fields["delta0"]);
    assert_eq!(a.fields["delta2"], a.fields["delta0"]);
    let live = face_centre(&a) - before;
    assert!(live.x > 0.1, "{live}");
    assert!(
        (live.y - live.x).abs() < 1e-9 && (live.z - live.x).abs() < 1e-9,
        "{live}"
    );
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at + vec2(40., 0.), false, Modifiers::NONE)],
    );
    settle(&mut a, &ctx);
    let moved = face_centre(&a) - before;
    assert!(
        (moved - live).length() < 1e-9,
        "kept after release: {moved}"
    );
}

/// #218 as reported: a cube in Item mode with Move on. "Same value" and a
/// typed X offset move the item on every axis.
#[test]
fn a_linked_typed_move_offset_moves_the_item_on_every_axis() {
    let (mut a, ctx, id) = item_app();
    a.activate(Tool::Move);
    settle(&mut a, &ctx);
    a.link_modes.insert("delta".into(), LinkMode::Copy);
    settle(&mut a, &ctx);
    let field = a.field_rects["delta0"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    a.fields.insert("delta0".into(), "1".into());
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![enter]);
    settle(&mut a, &ctx);
    assert_eq!(
        position(&a, id),
        DVec3::ONE,
        "fields {:?} {:?} {:?}, status {}",
        a.fields.get("delta0"),
        a.fields.get("delta1"),
        a.fields.get("delta2"),
        a.status
    );
}

/// #218 in the report's order: a cube in Item mode, Move on, "same
/// value", a drag on X's arrows, then 1 m typed into X with Enter. The
/// drag and the typed value both move the item on every axis. The field
/// still shows the drag (#3156), so the typed value replaces it: 1 m in all.
#[test]
fn the_reported_steps_move_the_item_on_every_axis() {
    let (mut a, ctx, id) = item_app();
    a.activate(Tool::Move);
    settle(&mut a, &ctx);
    a.link_modes.insert("delta".into(), LinkMode::Copy);
    settle(&mut a, &ctx);
    let at = arrows(&a, "delta0").center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![Event::PointerMoved(at + vec2(20., 0.))],
    );
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    a.scrub.as_mut().unwrap().held = None;
    for dx in [10., 20., 30.] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(at + vec2(dx, 0.))],
        );
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(at + vec2(30., 0.), false, Modifiers::NONE)],
    );
    settle(&mut a, &ctx);
    let dragged = position(&a, id);
    assert!(dragged.x > 0.1, "{dragged}");
    assert!(
        (dragged.y - dragged.x).abs() < 1e-9 && (dragged.z - dragged.x).abs() < 1e-9,
        "{dragged}"
    );
    let field = a.field_rects["delta0"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    a.fields.insert("delta0".into(), "1 m".into());
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![enter]);
    settle(&mut a, &ctx);
    let moved = position(&a, id);
    assert!(
        (moved - DVec3::ONE).length() < 1e-9,
        "moved {moved} in all, fields {:?} {:?} {:?}, status {}",
        a.fields.get("delta0"),
        a.fields.get("delta1"),
        a.fields.get("delta2"),
        a.status
    );
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// The Item Transform field (`translation0` ...) that has keyboard focus.
fn focused_item_field(a: &Operandi, ctx: &Context) -> Option<String> {
    let id = ctx.memory(|m| m.focused())?;
    let rect = ctx.read_response(id)?.rect;
    a.field_rects
        .iter()
        .find(|(k, r)| **r == rect && !k.ends_with("-arrows"))
        .map(|(k, _)| k.clone())
}

/// #159, UIC-51: Tab accepts the typed value and moves to the next field;
/// Shift+Tab accepts and moves back.
#[test]
fn tab_accepts_an_item_transform_field_and_moves_on() {
    let (mut a, ctx, id) = item_app();
    let field = a.field_rects["item-translation0"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    a.item_fields.insert("translation0".into(), "2".into());
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab, Modifiers::NONE)]);
    settle(&mut a, &ctx);
    assert_eq!(position(&a, id), DVec3::new(2., 0., 0.), "{}", a.status);
    assert_eq!(
        focused_item_field(&a, &ctx).as_deref(),
        Some("item-translation1")
    );
    a.item_fields.insert("translation1".into(), "3".into());
    draw_held(
        &mut a,
        &ctx,
        SIZE,
        vec![key(Key::Tab, Modifiers::SHIFT)],
        Modifiers::SHIFT,
    );
    settle(&mut a, &ctx);
    assert_eq!(position(&a, id), DVec3::new(2., 3., 0.), "{}", a.status);
    assert_eq!(
        focused_item_field(&a, &ctx).as_deref(),
        Some("item-translation0")
    );
    // The field shows the committed value, and one undo step each.
    assert_eq!(
        a.item_fields["translation1"],
        workspace::number_text(3., " m")
    );
    a.run(Command::Undo);
    assert_eq!(position(&a, id), DVec3::new(2., 0., 0.));
}

/// #159: tabbing through a field without typing writes nothing (no
/// rounding, no undo step); Esc drops what was typed.
#[test]
fn tabbing_past_or_escaping_an_item_field_changes_nothing() {
    let (mut a, ctx, id) = item_app();
    a.editor.scene.item_mut(id).unwrap().transform.translation.x = 1.0 / 3.0;
    a.item_field_owner = None;
    settle(&mut a, &ctx);
    let undo = a.editor.history.undo.len();
    let field = a.field_rects["item-translation0"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab, Modifiers::NONE)]);
    settle(&mut a, &ctx);
    assert_eq!(position(&a, id).x, 1.0 / 3.0);
    assert_eq!(a.editor.history.undo.len(), undo);
    a.item_fields.insert("translation1".into(), "5".into());
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape, Modifiers::NONE)]);
    settle(&mut a, &ctx);
    assert_eq!(position(&a, id).y, 0.);
    assert_eq!(
        a.item_fields["translation1"],
        workspace::number_text(0., " m")
    );
}

/// #159: a click elsewhere (here another field) accepts the typed value too.
#[test]
fn a_click_away_accepts_an_item_transform_field() {
    let (mut a, ctx, id) = item_app();
    let field = a.field_rects["item-translation2"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    a.item_fields.insert("translation2".into(), "4".into());
    // Click another field (Position X). Below the rows the panel now
    // holds the Shear rows and the Reset and Freeze buttons, so there is
    // no reliably empty spot to click there.
    let away = a.field_rects["item-translation0"].center();
    click(&mut a, &ctx, away, Modifiers::NONE);
    settle(&mut a, &ctx);
    assert_eq!(position(&a, id), DVec3::new(0., 0., 4.), "{}", a.status);
}

/// #159, UIC-51: a click on empty space in the 3D view accepts the typed
/// value, though the same click deselects the item and hides the field.
#[test]
fn a_click_that_deselects_still_accepts_an_item_transform_field() {
    let (mut a, ctx, id) = item_app();
    let field = a.field_rects["item-translation2"].center();
    click(&mut a, &ctx, field, Modifiers::NONE);
    a.item_fields.insert("translation2".into(), "4".into());
    // Empty space in the 3D view, beside the box.
    let away = pos2(SIZE.x * 0.4, SIZE.y * 0.5);
    click(&mut a, &ctx, away, Modifiers::NONE);
    settle(&mut a, &ctx);
    assert_eq!(a.editor.scene.selection.item, None, "the click deselects");
    assert_eq!(position(&a, id), DVec3::new(0., 0., 4.), "{}", a.status);
}

/// UIC-53: a click on Item Transform's arrows steps the channel (10 cm,
/// 5°, 0.1; Shift ten times that), each click one undo step; a drag still
/// changes it continuously.
#[test]
fn clicking_item_transform_arrows_steps_the_channel() {
    let (mut a, ctx, id) = item_app();
    let r = a.field_rects["item-translation1-arrows"];
    let right = pos2(r.right() - 2., r.center().y);
    let left = pos2(r.left() + 2., r.center().y);
    let steps = a.editor.history.undo.len();
    click(&mut a, &ctx, right, Modifiers::NONE);
    assert!((position(&a, id).y - 0.1).abs() < 1e-9, "{}", a.status);
    click(&mut a, &ctx, right, Modifiers::SHIFT);
    assert!((position(&a, id).y - 1.1).abs() < 1e-9, "{}", a.status);
    click(&mut a, &ctx, left, Modifiers::NONE);
    assert!((position(&a, id).y - 1.0).abs() < 1e-9, "{}", a.status);
    assert_eq!(position(&a, id).x, 0.);
    assert_eq!(
        a.editor.history.undo.len(),
        steps + 3,
        "one undo step per click"
    );
    a.execute("app.undo");
    assert!((position(&a, id).y - 1.1).abs() < 1e-9, "{}", a.status);
    // Rotation steps 5°.
    let r = a.field_rects["item-rotation2-arrows"];
    click(
        &mut a,
        &ctx,
        pos2(r.right() - 2., r.center().y),
        Modifiers::NONE,
    );
    let z = a.editor.scene.item(id).unwrap().transform.rotation.z;
    assert!((z.to_degrees() - 5.).abs() < 1e-9, "{z}");
}
