//! The close button of a floating panel's window (panel_close.rs, #3166).
use crate::floating::Panel;
use crate::panel_dot::{Dot, TabSource};
use crate::panel_registry::PanelKind as K;
use crate::tests::{box_app, draw};
use crate::*;
use operandi_layout::Pane;

const SIZE: Vec2 = vec2(1440., 900.);

/// One frame in which the system says the window's close button was pressed.
/// In tests egui draws floating windows inside the main one, so the main
/// window's event reaches them.
fn press_close(a: &mut Operandi, ctx: &Context) {
    let mut raw = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
        focused: true,
        ..Default::default()
    };
    let root = raw.viewports.entry(egui::ViewportId::ROOT).or_default();
    root.events.push(egui::ViewportEvent::Close);
    let _ = ctx.run(raw, |ctx| {
        a.begin_input(ctx);
        a.compose(ctx);
        a.keyboard(ctx);
    });
    let _ = draw(a, ctx, SIZE, vec![]);
}

/// `kind` shown by its command, then floated out of its tab row.
fn floated(a: &mut Operandi, ctx: &Context, kind: K) -> Pane {
    a.reveal_registry_panel(kind).unwrap();
    let _ = draw(a, ctx, SIZE, vec![]);
    let row = [Panel::Items, Panel::Properties]
        .into_iter()
        .find(|&row| a.sidebar_group(row).contains(kind))
        .expect("in a side column");
    a.float_tab(TabSource::Panel(row, kind)).unwrap();
    for _ in 0..2 {
        let _ = draw(a, ctx, SIZE, vec![]);
    }
    a.registry_dock_pane(kind).expect("a panel of its own")
}

/// #3166: the Command History closes with its window, leaves the docked
/// layout as it was, and its command brings it back.
#[test]
fn closing_a_floating_panels_window_closes_the_panel() {
    for kind in [K::CommandHistory, K::ShaderTree, K::Statistics] {
        let ctx = Context::default();
        let mut a = box_app();
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
        let pane = floated(&mut a, &ctx, kind);
        assert!(a.views.window_of(pane).is_some(), "{kind:?} floats");
        let docked = a.views.main.clone();

        press_close(&mut a, &ctx);
        assert!(a.views.windows.is_empty(), "{kind:?}: {}", a.status);
        assert!(!a.registry_panel_open(kind), "{kind:?} is closed");
        assert!(a.views.dock_tabs.is_empty(), "{kind:?}");
        assert_eq!(a.views.main, docked, "{kind:?}: nothing docked");

        a.reveal_registry_panel(kind).unwrap();
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
        assert!(a.registry_panel_open(kind), "{kind:?} opens again");
    }
}

/// Every tab of the window closes, not only the one in front.
#[test]
fn closing_a_window_of_tabs_closes_them_all() {
    let ctx = Context::default();
    let mut a = box_app();
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    let first = floated(&mut a, &ctx, K::CommandHistory);
    let second = floated(&mut a, &ctx, K::Statistics);
    let window = |a: &Operandi, pane| a.views.window_of(pane).expect("floating");
    a.apply_window_drop(
        crate::floating::DockWindow::Tree(window(&a, second)),
        crate::panel_dot::DockTarget::FloatTabs(window(&a, first)),
    )
    .unwrap();
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.views.windows.len(), 1, "one window of two tabs");

    press_close(&mut a, &ctx);
    assert!(a.views.windows.is_empty(), "{}", a.status);
    assert!(!a.registry_panel_open(K::CommandHistory));
    assert!(!a.registry_panel_open(K::Statistics));
}

/// Tool Properties is part of every layout: it docks back.
#[test]
fn closing_a_fixed_panels_window_docks_it_back() {
    let ctx = Context::default();
    let mut a = box_app();
    let _ = draw(&mut a, &ctx, SIZE, vec![]);
    a.float_dock_grip(Dot::ToolProperties, [300., 400.], Some([100., 100.]))
        .unwrap();
    for _ in 0..2 {
        let _ = draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(a.views.window_of(Pane::ToolProperties).is_some());
    press_close(&mut a, &ctx);
    assert!(a.views.windows.is_empty(), "{}", a.status);
    assert!(
        a.views
            .main
            .tiles
            .find_pane(&Pane::ToolProperties)
            .is_some()
    );
}
