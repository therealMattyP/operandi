//! UIC-326 (Jason 2026-12-13, "Icons on Properties panel rows"): the haul
//! cell on the Properties panel's channel rows assigns, shows and clears
//! Channel Haul assignments like the Channels panel's Haul column.
use crate::tests::{box_app, draw};
use crate::*;
use operandi_core::animation::ChannelKey;
use operandi_core::haul::{Axis, Button, Slot};

const SIZE: egui::Vec2 = egui::vec2(1400., 900.);

fn frames(a: &mut Operandi, ctx: &Context, n: usize) {
    for _ in 0..n {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
}

/// The haul cell of the Properties row for channel `name` of item `id`.
fn cell(ctx: &Context, id: u64, name: &str) -> Rect {
    let channels = format!("{id}:{name}");
    ctx.data(|d| d.get_temp::<Rect>(Id::new(("row-haul", channels.as_str()))))
        .unwrap_or_else(|| panic!("{name} has no haul cell"))
}

/// A drag with `button` from `from` by `by`, in small steps.
fn drag(a: &mut Operandi, ctx: &Context, button: PointerButton, from: Pos2, by: Vec2) {
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(from)]);
    let _ = draw(a, ctx, SIZE, vec![press(from, true)]);
    for k in 1..=4 {
        let at = from + by * (k as f32 / 4.);
        let _ = draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    }
    let _ = draw(a, ctx, SIZE, vec![press(from + by, false)]);
    frames(a, ctx, 2);
}

#[test]
fn a_drag_on_a_position_rows_haul_cell_assigns_it_and_turns_channel_haul_on() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    // CC-30: only selected channels' rows show the haul button.
    let picked = [ChannelKey::new(id, "pos.X"), ChannelKey::new(id, "pos.Y")];
    a.editor.select_channels(&picked, false);
    frames(&mut a, &ctx, 3);
    let rect = cell(&ctx, id, "pos.Y");
    let label = cell(&ctx, id, "pos.X");
    assert!(rect.top() > label.top(), "rows in order");
    let undo = a.editor.history.undo.len();
    drag(
        &mut a,
        &ctx,
        PointerButton::Secondary,
        rect.center(),
        vec2(0., -12.),
    );
    let key = ChannelKey::new(id, "pos.Y");
    assert_eq!(
        a.editor.scene.animation.hauls.get(&key),
        Some(&Slot {
            button: Button::Right,
            axis: Axis::Up
        }),
        "{}",
        a.status
    );
    assert!(a.editor.anim.selected_channels.contains(&key));
    assert!(
        a.editor.session.channel_haul.is_some(),
        "Channel Haul is on"
    );
    assert!(a.editor.history.undo.len() > undo, "undoable");
}

#[test]
fn only_number_channels_get_a_cell_and_clear_this_removes_the_assignment() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    frames(&mut a, &ctx, 3);
    let key = ChannelKey::new(id, "rot.X");
    let row = a
        .row_haul(std::slice::from_ref(&key), false)
        .expect("a number");
    assert!(!row.own && !row.any);
    a.execute(&format!(
        "operandi.channel.haulAssign channels:{} button:middle axis:sideways",
        key.text()
    ));
    let row = a.row_haul(std::slice::from_ref(&key), false).unwrap();
    assert!(row.own && row.any);
    for line in crate::anim::properties_haul::haul_lines(
        crate::anim::channels_list_haul::HaulAsk::ClearThis,
        &row,
    ) {
        a.execute(&line);
    }
    assert!(!a.editor.scene.animation.hauls.contains_key(&key));
}

#[test]
fn an_unselected_row_shows_no_haul_button_until_its_channel_is_picked() {
    // CC-30: the haul button is for picked channels (and ones with an
    // assignment of their own); the label click picks (CC-20).
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    frames(&mut a, &ctx, 3);
    let has = |ctx: &Context, name: &str| {
        let channels = format!("{id}:{name}");
        ctx.data(|d| d.get_temp::<Rect>(Id::new(("row-haul", channels.as_str()))))
            .is_some()
    };
    assert!(!has(&ctx, "pos.Z"));
    a.editor
        .select_channels(&[ChannelKey::new(id, "pos.Z")], false);
    frames(&mut a, &ctx, 2);
    assert!(has(&ctx, "pos.Z"));
}
