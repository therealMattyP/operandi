//! The shared Schematic level shell (plan 3.6, #2548).

use crate::node_canvas::events::CanvasEvent;
use crate::node_canvas::marking::{CanvasTool, SelectOp};
use crate::node_canvas::model::{BoxId, CanvasBox, CanvasModel};
use crate::nodes::schematic_level::{LevelShell, fit_bounds};
use eframe::egui::{Modifiers, Pos2, Rect};
use std::collections::BTreeSet;

fn model() -> CanvasModel {
    let b = |key: &str, x: f32| CanvasBox {
        id: BoxId::new(key),
        rect: [x, 0., 100., 50.],
        ..CanvasBox::default()
    };
    CanvasModel {
        boxes: vec![b("a", 0.), b("b", 300.)],
        ..CanvasModel::default()
    }
}

#[test]
fn fit_frames_every_node_or_only_the_selected_ones() {
    let m = model();
    let all = fit_bounds(&m, None);
    assert_eq!(
        all,
        Rect::from_min_max(Pos2::new(0., 0.), Pos2::new(400., 50.))
    );
    let only: BTreeSet<String> = ["b".to_owned()].into();
    let sel = fit_bounds(&m, Some(&only));
    assert_eq!(
        sel,
        Rect::from_min_max(Pos2::new(300., 0.), Pos2::new(400., 50.))
    );
    let empty = fit_bounds(&CanvasModel::default(), None);
    assert_eq!(empty, Rect::from_min_max(Pos2::ZERO, Pos2::ZERO));
}

#[test]
fn a_click_selects_alone_and_shift_or_cmd_click_toggles_ng160() {
    let mut s = LevelShell::default();
    s.mods = Modifiers::NONE;
    s.clicked(Some("a".into()), None);
    s.mods = Modifiers::SHIFT;
    s.clicked(Some("b".into()), None);
    assert_eq!(keys(&s.selected), ["a", "b"]);
    s.mods = Modifiers::COMMAND;
    s.clicked(Some("a".into()), None);
    assert_eq!(keys(&s.selected), ["b"], "a click that adds toggles");
    s.mods = Modifiers::NONE;
    s.clicked(None, Some("w1".into()));
    assert!(s.selected.is_empty());
    assert_eq!(keys(&s.selected_wires), ["w1"]);
    s.select_only(None, None);
    assert!(s.selected.is_empty() && s.selected_wires.is_empty());
}

#[test]
fn a_box_drag_selects_and_a_cut_disarms_and_passes_on_ng162_ng184a() {
    let mut s = LevelShell::default();
    let marked = CanvasEvent::Marked {
        boxes: vec![BoxId::new("a"), BoxId::new("b")],
        wires: vec!["w".into()],
        op: SelectOp::Replace,
    };
    assert!(s.take_selection(marked).is_none(), "the shell keeps it");
    assert_eq!(keys(&s.selected), ["a", "b"]);
    assert_eq!(keys(&s.selected_wires), ["w"]);
    let add = CanvasEvent::Marked {
        boxes: vec![BoxId::new("c")],
        wires: vec![],
        op: SelectOp::Add,
    };
    s.take_selection(add);
    assert_eq!(keys(&s.selected), ["a", "b", "c"]);
    s.cut_armed = true;
    assert_eq!(s.tool(false), CanvasTool::Cut);
    let cut = s.take_selection(CanvasEvent::Cut {
        wires: vec!["w".into()],
    });
    assert!(
        matches!(cut, Some(CanvasEvent::Cut { .. })),
        "the level cuts"
    );
    assert!(!s.cut_armed);
    assert_eq!(s.tool(false), CanvasTool::Box);
    assert_eq!(s.tool(true), CanvasTool::Lasso);
    let other = s.take_selection(CanvasEvent::DeleteKey { backspace: false });
    assert!(matches!(other, Some(CanvasEvent::DeleteKey { .. })));
}

fn keys(set: &BTreeSet<String>) -> Vec<&str> {
    set.iter().map(String::as_str).collect()
}

#[test]
fn a_fit_is_due_after_asking_and_zoom_reset_keeps_the_pan() {
    let mut s = LevelShell::default();
    s.view.fitted = true;
    s.view.zoom = 2.5;
    s.view.pan = eframe::egui::vec2(10., 20.);
    s.fit(true);
    assert!(!s.view.fitted, "Fit asks for a new frame");
    s.zoom_reset();
    assert_eq!(s.zoom(), 1.);
    assert_eq!(s.view.pan, eframe::egui::vec2(10., 20.));
}
