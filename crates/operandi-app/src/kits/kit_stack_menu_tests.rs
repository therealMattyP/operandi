//! #2858: a click into a text field of a kit stack's menu edits the field
//! and leaves the menu open, in every menu the stack opens.
use crate::*;
use egui::PointerButton::{Primary, Secondary};
use operandi_core::kit_panel::KitView;

const SIZE: Vec2 = vec2(700., 400.);
/// Away from the menus and the rows.
const OUTSIDE: Pos2 = pos2(30., 380.);

const FILE: &str = r#"{
    "command": "menus.change",
    "columns": [{"key": "name", "label": "Name", "width": 200}],
    "rows": [{"id": "a", "cells": {"name": "Row A"}, "menu": [
        {"field": {"key": "name", "label": "Title", "kind": "label", "value": "in row"}},
        {"field": {"key": "mode", "label": "Mode", "kind": "choice", "value": "Normal",
                   "choices": ["Normal", "Add"]}},
        {"label": "Row More", "items": [
            {"field": {"key": "sub", "label": "Sub", "kind": "label", "value": "in submenu"}}]},
        {"label": "Row Command", "action": "go"}]}],
    "menu": [{"label": "Top", "items": [
        {"field": {"key": "top", "label": "Head", "kind": "label", "value": "in top"}}]}]
}"#;

/// A stack view on screen, driven with the mouse and keys.
struct Shown {
    app: Operandi,
    ctx: Context,
    view: KitView,
    file: PathBuf,
    time: f64,
    texts: Vec<(String, Pos2)>,
    commands: Vec<String>,
}

impl Shown {
    fn new(test: &str) -> Self {
        let name = format!("operandi-stack-menu-{test}-{}.json", std::process::id());
        let file = std::env::temp_dir().join(&name);
        std::fs::write(&file, FILE).unwrap();
        let decl = format!(r#"{{"id": "view", "label": "Menus", "stack": "{{temp}}/{name}"}}"#);
        let mut shown = Self {
            app: Operandi::empty(),
            ctx: Context::default(),
            view: KitView {
                kit: "menus".into(),
                kit_name: "Menus".into(),
                decl: serde_json::from_str(&decl).unwrap(),
            },
            file,
            time: 0.,
            texts: Vec::new(),
            commands: Vec::new(),
        };
        shown.frame(vec![]);
        shown.frame(vec![]);
        shown
    }

    fn frame(&mut self, events: Vec<egui::Event>) {
        self.time += 0.1;
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(self.time),
            events,
            ..Default::default()
        };
        let (app, view, commands) = (&mut self.app, &self.view, &mut self.commands);
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                app.kit_stack(ui, 1, view, ui.available_rect_before_wrap(), commands);
            });
        });
        self.texts.clear();
        for clipped in &output.shapes {
            texts_in(&clipped.shape, &mut self.texts);
        }
    }

    /// The middle of the text `want`, where it is on screen.
    fn text(&self, want: &str) -> Option<Pos2> {
        let found = self.texts.iter().find(|(text, _)| text.contains(want));
        found.map(|&(_, at)| at)
    }

    fn click(&mut self, pos: Pos2, button: egui::PointerButton) {
        self.frame(vec![egui::Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            self.frame(vec![egui::Event::PointerButton {
                pos,
                button,
                pressed,
                modifiers: Default::default(),
            }]);
        }
        // What the click opened or closed is drawn a frame later.
        self.frame(vec![]);
        self.frame(vec![]);
    }

    fn click_text(&mut self, want: &str, button: egui::PointerButton) {
        let at = self
            .text(want)
            .unwrap_or_else(|| panic!("no {want}: {:?}", self.texts));
        self.click(at, button);
    }

    /// Click into the field that shows `old`, type and press Return.
    fn retype(&mut self, old: &str) {
        self.click_text(old, Primary);
        assert!(self.text(old).is_some(), "the menu with {old} closed");
        let select_all = egui::Event::Key {
            key: Key::A,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::COMMAND,
        };
        self.frame(vec![select_all, egui::Event::Text("new".into())]);
        self.frame(vec![tests::key(Key::Enter)]);
    }
}

impl Drop for Shown {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.file);
    }
}

fn texts_in(shape: &egui::Shape, out: &mut Vec<(String, Pos2)>) {
    match shape {
        egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| texts_in(s, out)),
        egui::Shape::Text(t) => {
            let middle = t.pos + t.galley.rect.center().to_vec2();
            out.push((t.galley.text().into(), middle));
        }
        _ => {}
    }
}

#[test]
fn a_row_menus_text_field_takes_typing_and_a_click_outside_closes_it() {
    let mut s = Shown::new("row");
    s.click_text("Row A", Secondary);
    s.commands.clear();
    s.retype("in row");
    assert_eq!(
        s.commands,
        ["menus.change action:set id:{a} key:{name} value:{new}"]
    );
    assert!(s.text("Row Command").is_some(), "still open");
    s.click(OUTSIDE, Primary);
    assert!(s.text("Row Command").is_none(), "closed");
}

#[test]
fn a_submenus_text_field_takes_typing() {
    let mut s = Shown::new("submenu");
    s.click_text("Row A", Secondary);
    s.click_text("Row More", Primary);
    s.commands.clear();
    s.retype("in submenu");
    assert_eq!(
        s.commands,
        ["menus.change action:set id:{a} key:{sub} value:{new}"]
    );
}

#[test]
fn a_top_buttons_text_field_takes_typing() {
    let mut s = Shown::new("top");
    s.click_text("Top", Primary);
    s.retype("in top");
    assert_eq!(
        s.commands,
        ["menus.change action:set id:{} key:{top} value:{new}"]
    );
    s.click(OUTSIDE, Primary);
    assert!(s.text("Head").is_none(), "closed");
}

#[test]
fn a_menus_command_still_closes_it() {
    let mut s = Shown::new("command");
    s.click_text("Row A", Secondary);
    s.commands.clear();
    s.click_text("Row Command", Primary);
    assert_eq!(s.commands, ["menus.change action:go id:{a}"]);
    assert!(s.text("Row Command").is_none(), "closed");
}

/// A choice's list is a popup of its own: picking from it sets the value.
#[test]
fn a_row_menus_choice_opens_its_list_and_sets_the_value() {
    let mut s = Shown::new("choice");
    s.click_text("Row A", Secondary);
    s.commands.clear();
    s.click_text("Normal", Primary);
    s.click_text("Add", Primary);
    assert_eq!(
        s.commands,
        ["menus.change action:set id:{a} key:{mode} value:{Add}"]
    );
    eprintln!(
        "menu open after the pick: {}",
        s.text("Row Command").is_some()
    );
}
