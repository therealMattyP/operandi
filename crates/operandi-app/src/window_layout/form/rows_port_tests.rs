//! NG-178c: a Properties channel row's menu asks the app why its node
//! port entries are greyed; the app answers once a frame, from the map
//! command's own refusals.
use super::rows::{node_port_entries, port_why, take_port_menu};
use crate::tests::box_app;
use crate::*;

/// Draws the entries for `channels` in a bare egui frame.
fn draw_entries(channels: &[String]) {
    let ctx = egui::Context::default();
    let _ = ctx.run(egui::RawInput::default(), |ctx| {
        egui::CentralPanel::default().show(ctx, |ui| node_port_entries(ui, channels));
    });
}

#[test]
fn ng178c_a_properties_menu_gets_its_reasons_from_the_app() {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let id = a.editor.scene.active().unwrap().id;
    let channels = vec![format!("{id}:pos.X")];
    draw_entries(&channels);
    assert_eq!(
        take_port_menu(),
        Some(channels.clone()),
        "the open menu says which row"
    );
    // Nothing open: the app has nothing to answer.
    a.answer_port_menu();
    draw_entries(&channels);
    a.answer_port_menu();
    assert_eq!(port_why(), Some((channels.clone(), [None, None])));
    a.execute(&format!(
        "operandi.graph.map node:item:{id} channel:pos.X as:input"
    ));
    draw_entries(&channels);
    a.answer_port_menu();
    let (_, why) = port_why().unwrap();
    assert!(
        why[0]
            .as_deref()
            .is_some_and(|w| w.contains("already mapped")),
        "{why:?}"
    );
}
