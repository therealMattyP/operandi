//! F2, F3 and F4: the toolbox popovers.
use super::panel_popover::PopPanel;
use super::tool_set_popover::{BRUSH_LINE, MODELING_LINE, SETUP_LINE};
use crate::tests::{box_app, draw};
use crate::toolbox::{Category, ToolSet};
use crate::*;

const SIZE: Vec2 = Vec2::new(1400., 900.);

fn app() -> (Operandi, Context) {
    let mut a = box_app();
    let ctx = Context::default();
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = Event::PointerMoved(pos2(700., 60.));
    draw(&mut a, &ctx, SIZE, vec![at]);
    (a, ctx)
}

/// Whether `text` was painted.
fn painted(out: &egui::FullOutput, text: &str) -> bool {
    fn has(shape: &egui::Shape, text: &str) -> bool {
        match shape {
            egui::Shape::Text(t) => t.galley.text() == text,
            egui::Shape::Vec(all) => all.iter().any(|s| has(s, text)),
            _ => false,
        }
    }
    out.shapes.iter().any(|s| has(&s.shape, text))
}

fn shown(a: &Operandi) -> Option<PopPanel> {
    a.panel_popovers.active.as_ref().map(|p| p.panel.clone())
}

#[test]
fn each_key_opens_its_set_and_closes_it_again() {
    let (mut a, ctx) = app();
    let docked = (a.layouts.tool_set, a.category);
    for (line, set, name) in [
        (MODELING_LINE, ToolSet::Model, "Modeling Tools"),
        (BRUSH_LINE, ToolSet::Brush, "Brush Tools"),
        (SETUP_LINE, ToolSet::Setup, "Setup Tools"),
    ] {
        let scene = a.editor.scene.clone();
        a.execute(line);
        assert_eq!(shown(&a), Some(PopPanel::ToolSet(set)));
        draw(&mut a, &ctx, SIZE, vec![]);
        let out = draw(&mut a, &ctx, SIZE, vec![]);
        assert!(painted(&out, name), "{name} on the title strip");
        assert_eq!((a.layouts.tool_set, a.category), docked, "{name}");
        a.execute(line);
        assert_eq!(shown(&a), None, "{name}");
        assert!(a.editor.scene == scene);
    }
}

/// A tab picked in the popover is still there next time, and the docked
/// toolbox keeps its own.
#[test]
fn a_popover_remembers_its_own_tab() {
    let (mut a, ctx) = app();
    let docked = a.category;
    a.panel_popovers.tool_tabs = vec![(ToolSet::Model, Category::Edge)];
    a.execute(MODELING_LINE);
    for _ in 0..2 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert_eq!(
        a.panel_popovers.tool_tabs,
        [(ToolSet::Model, Category::Edge)]
    );
    assert_eq!(a.category, docked);
}

/// The active tool's properties sit below the tools.
#[test]
fn the_active_tools_properties_show_below_its_tools() {
    let (mut a, ctx) = app();
    a.activate(Tool::Box);
    a.execute(MODELING_LINE);
    for _ in 0..3 {
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    let popover = a.panel_popovers.active.as_ref().unwrap().rect.unwrap();
    let props = a.toolbox_rects["Tool Properties"];
    let tools = a.toolbox_rects[crate::tool_tab_cycle::DRAWER];
    assert!(popover.contains_rect(props), "{popover:?} {props:?}");
    assert!(tools.bottom() <= props.top(), "{tools:?} {props:?}");
}
