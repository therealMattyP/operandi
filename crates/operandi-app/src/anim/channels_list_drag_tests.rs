//! Dragging channels out of the Channels panel (CHL-101, CHL-103).
use crate::anim::channels_list_ui::RowFor;
use crate::form::rows::ChannelDrag;
use crate::tests::box_app;
use crate::*;

const SIZE: Vec2 = vec2(420., 900.);

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<egui::Event>) {
    let input = egui::RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        events,
        ..Default::default()
    };
    let _ = ctx.run(input, |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| {
            let rect = ui.max_rect();
            a.channels_list_panel(ui, rect);
        });
    });
}

fn button(pos: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// Draws twice, then drags from the name of the row for `channel` by
/// `dx` pixels; returns the app and context with the drag still held.
fn drag_row(channel: &str, select_first: bool, dx: f32) -> (Operandi, Context, u64) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    a.execute(&format!("select.item item:{id}"));
    let ctx = Context::default();
    theme::install(&ctx);
    frame(&mut a, &ctx, vec![]);
    frame(&mut a, &ctx, vec![]);
    if select_first {
        a.execute(&format!(
            "operandi.channel.select channels:{id}:rot.Y,{id}:scl.Z"
        ));
        frame(&mut a, &ctx, vec![]);
    }
    let index = a
        .channels_list
        .rows
        .iter()
        .position(|r| matches!(r, RowFor::Channel(ks) if ks[0].text() == format!("{id}:{channel}")))
        .unwrap();
    let rect = a
        .channels_list
        .tree
        .rects
        .iter()
        .find(|(k, _)| *k == index as u32)
        .unwrap()
        .1;
    let start = pos2(rect.left() + 60., rect.center().y);
    frame(&mut a, &ctx, vec![egui::Event::PointerMoved(start)]);
    frame(&mut a, &ctx, vec![button(start, true)]);
    let end = start + vec2(dx, 0.);
    frame(&mut a, &ctx, vec![egui::Event::PointerMoved(end)]);
    frame(
        &mut a,
        &ctx,
        vec![egui::Event::PointerMoved(end + vec2(1., 0.))],
    );
    (a, ctx, id)
}

#[test]
fn dragging_a_channel_name_carries_it_for_the_schematic() {
    let (_a, ctx, id) = drag_row("pos.X", false, 40.);
    let drag = egui::DragAndDrop::payload::<ChannelDrag>(&ctx).expect("a payload");
    assert_eq!(drag.channels, [format!("{id}:pos.X")]);
    assert!(!drag.selected, "an unselected row brings only itself");
}

#[test]
fn a_selected_row_brings_every_selected_channel() {
    let (_a, ctx, id) = drag_row("rot.Y", true, 40.);
    let drag = egui::DragAndDrop::payload::<ChannelDrag>(&ctx).expect("a payload");
    assert_eq!(drag.channels, [format!("{id}:rot.Y")]);
    assert!(drag.selected);
}

#[test]
fn a_press_with_no_move_is_a_click_not_a_drag() {
    let (a, ctx, id) = drag_row("pos.X", false, 0.);
    assert!(
        egui::DragAndDrop::payload::<ChannelDrag>(&ctx).is_none(),
        "inside the dead zone nothing is picked up"
    );
    let _ = (a, id);
}

#[test]
fn letting_go_on_the_schematic_makes_ports() {
    let (mut a, _ctx, id) = drag_row("pos.X", false, 40.);
    let drag = ChannelDrag {
        channels: vec![format!("{id}:pos.X")],
        selected: false,
    };
    // The Schematic reads the payload through this line (rig_ui_tests).
    let line = a.schematic_channels_line(&drag, pos2(0., 0.));
    assert!(
        line.is_some(),
        "the Schematic accepts a Channels-panel drag"
    );
}
