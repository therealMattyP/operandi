//! Panel popovers (panel_popover.rs; the Panels pie, Jason 2026-11-28):
//! one panel on its own near the pointer, beside the docked one, closing
//! on outside clicks unless pinned.
use crate::panel_popover::{PopPanel, line_panel};
use crate::panel_registry::PanelKind;
use crate::tests::{box_app, draw, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1400., 900.);

fn frame(a: &mut Operandi, ctx: &Context, events: Vec<Event>) {
    draw(a, ctx, SIZE, events);
}

/// Every popover panel has a line that names it back, and unknown ones
/// only report.
#[test]
fn every_panel_has_a_line() {
    for panel in PopPanel::all() {
        let line = panel.line();
        assert_eq!(line_panel(&line), Some(panel), "{line}");
    }
    assert_eq!(
        PopPanel::from_id("shaderTree"),
        Some(PopPanel::Kind(PanelKind::ShaderTree))
    );
    assert_eq!(
        line_panel("operandi.panel.popover items"),
        Some(PopPanel::Kind(PanelKind::Items))
    );
    let mut a = box_app();
    a.execute("operandi.panel.popover panel:nothing");
    assert!(a.status.contains("no panel nothing"), "{}", a.status);
    assert!(a.panel_popovers.active.is_none());
}

/// Items opens on its own, near the pointer, and the docked panels stay
/// where they are: nothing floats, no palette opens.
#[test]
fn items_pops_out_alone_beside_the_docked_panels() {
    let mut a = box_app();
    let ctx = Context::default();
    let at = pos2(600., 400.);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    let docked = a.viewport_rect;
    a.execute("operandi.panel.popover panel:items");
    frame(&mut a, &ctx, vec![]);
    let rect = a
        .panel_popovers
        .active
        .as_ref()
        .and_then(|p| p.rect)
        .expect("drawn");
    assert!(rect.contains(at), "the pointer starts inside: {rect:?}");
    assert!(!a.is_floating(crate::floating::Panel::Items));
    assert!(!a.palette_open("items"));
    assert_eq!(a.viewport_rect, docked, "the side column is untouched");
    // Only one popover: Properties replaces it, and draws beside the
    // docked Properties.
    a.execute("operandi.panel.popover panel:properties");
    assert!(a.panel_popover_open(&PopPanel::Kind(PanelKind::Properties)));
    assert!(!a.panel_popover_open(&PopPanel::Kind(PanelKind::Items)));
    frame(&mut a, &ctx, vec![]);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(4., 4.))]);
    assert!(a.panel_popovers.active.is_some());
}

/// The same outside click dismisses an unpinned panel and leaves a pinned one open.
#[test]
fn outside_click_closes_it_unless_pinned() {
    let mut a = box_app();
    let ctx = Context::default();
    let at = pos2(600., 400.);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    a.execute("operandi.panel.popover panel:toolbox");
    frame(&mut a, &ctx, vec![]);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(4., 4.))]);
    assert!(a.panel_popovers.active.is_some(), "still over it");
    let rect = a.panel_popovers.active.as_ref().unwrap().rect.unwrap();
    let outside = pos2(rect.right() + 60., rect.center().y);
    frame(&mut a, &ctx, vec![Event::PointerMoved(outside)]);
    assert!(
        a.panel_popovers.active.is_some(),
        "hovering outside stays open"
    );
    for pressed in [true, false] {
        frame(
            &mut a,
            &ctx,
            vec![pointer(outside, pressed, Modifiers::NONE)],
        );
    }
    assert!(a.panel_popovers.active.is_none(), "outside click closes");
    // Pinned, it stays.
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    a.execute("operandi.panel.popover panel:toolbox");
    frame(&mut a, &ctx, vec![]);
    a.panel_popovers.active.as_mut().unwrap().pinned = true;
    frame(&mut a, &ctx, vec![Event::PointerMoved(outside)]);
    for pressed in [true, false] {
        frame(
            &mut a,
            &ctx,
            vec![pointer(outside, pressed, Modifiers::NONE)],
        );
    }
    assert!(a.panel_popovers.active.is_some(), "pinned stays");
    // Esc closes an unpinned one; running its line again closes any.
    a.execute("operandi.panel.popover panel:toolbox");
    assert!(a.panel_popovers.active.is_none());
}

/// The Timeline and Graph Editor pop out too, drawing their usual
/// contents in the popover.
#[test]
fn timeline_and_graph_editor_pop_out() {
    let mut a = box_app();
    let ctx = Context::default();
    frame(&mut a, &ctx, vec![Event::PointerMoved(pos2(500., 400.))]);
    for id in ["timeline", "graphEditor"] {
        a.execute(&format!("operandi.panel.popover panel:{id}"));
        frame(&mut a, &ctx, vec![]);
        let p = a.panel_popovers.active.as_ref().expect(id);
        assert_eq!(p.panel.id(), id);
        assert!(
            p.rect.is_some_and(|r| r.width() > 600.),
            "{id}: {:?}",
            p.rect
        );
    }
    assert!(!a.timeline.open, "the docked timeline stays as it was");
    // With the docked timeline showing too.
    a.timeline.open = true;
    a.execute("operandi.panel.popover panel:timeline");
    frame(&mut a, &ctx, vec![]);
    frame(&mut a, &ctx, vec![]);
    assert!(a.panel_popover_open(&PopPanel::Timeline));
}

/// Jason, 2026-11-28: the docked panel stays live beside its popover.
/// The docked Items list keeps its rows (and the drag code their rects)
/// while the Items popover shows, and the Toolbox and Timeline draw in
/// both places at once.
#[test]
fn the_docked_copy_stays_live_beside_the_popover() {
    let mut a = box_app();
    let ctx = Context::default();
    let at = pos2(600., 400.);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    let docked_rows = a.scene_rows.clone();
    assert!(!docked_rows.is_empty(), "the docked list has rows");
    let column = a.viewport_rect.right();
    assert!(docked_rows.values().all(|r| r.left() >= column));
    a.execute("operandi.panel.popover panel:items");
    frame(&mut a, &ctx, vec![]);
    let rect = a.panel_popovers.active.as_ref().unwrap().rect.unwrap();
    assert!(
        a.scene_rows.values().all(|r| rect.contains(r.center())),
        "over the popover, its rows are the ones picked: {:?}",
        a.scene_rows
    );
    // Pinned, with the pointer back over the docked list: its rows again.
    a.panel_popovers.active.as_mut().unwrap().pinned = true;
    let over = docked_rows.values().next().unwrap().center();
    frame(&mut a, &ctx, vec![Event::PointerMoved(over)]);
    frame(&mut a, &ctx, vec![]);
    assert!(a.panel_popovers.active.is_some());
    assert_eq!(a.scene_rows, docked_rows, "the docked list is live");
    a.panel_popovers.active = None;
    for id in ["toolbox", "timeline"] {
        a.timeline.open = true;
        frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
        a.execute(&format!("operandi.panel.popover panel:{id}"));
        frame(&mut a, &ctx, vec![]);
        frame(&mut a, &ctx, vec![]);
        assert!(a.panel_popovers.active.is_some(), "{id}");
        a.panel_popovers.active = None;
    }
}

/// A kit's panel opens as a popover by its `kit.` id, with its own label
/// on the strip; a pinned popover stays when another opens, and its line
/// closes it again.
#[test]
fn kit_panels_pop_over_and_pinned_ones_stay() {
    use operandi_core::kit_manifest::PanelDecl;
    use operandi_core::kit_panel;
    let decl: PanelDecl = serde_json::from_value(
        serde_json::json!({"id": "kernel", "label": "Popover Kernel", "status": "ready"}),
    )
    .unwrap();
    kit_panel::set_kit_panels("popover_kit", "Popover Kit", &[decl]);
    let kernel =
        line_panel("operandi.panel.popover panel:kit.popover_kit.kernel").expect("a kit panel");
    assert_eq!(kernel, PopPanel::Kit("popover_kit.kernel".into()));
    assert_eq!(kernel.id(), "kit.popover_kit.kernel");
    assert_eq!(kernel.title(), "Popover Kernel");
    assert_eq!(PopPanel::from_id("kit.popover_kit.nothing"), None);
    let mut a = box_app();
    let ctx = Context::default();
    let at = pos2(600., 400.);
    frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
    a.execute(&kernel.line());
    frame(&mut a, &ctx, vec![]);
    assert!(a.panel_popover_open(&kernel));
    a.panel_popovers.active.as_mut().unwrap().pinned = true;
    // Another popover opens beside the pinned one.
    a.execute("operandi.panel.popover panel:toolbox");
    frame(&mut a, &ctx, vec![]);
    assert!(a.panel_popover_open(&kernel), "the pinned one stays");
    assert!(a.panel_popover_open(&PopPanel::Toolbox));
    assert_eq!(a.panel_popovers.pinned.len(), 1);
    assert!(a.panel_popovers.pinned[0].rect.is_some(), "drawn");
    // Clicking outside closes the unpinned one only.
    frame(&mut a, &ctx, vec![Event::PointerMoved(at + vec2(4., 4.))]);
    let outside = pos2(20., 880.);
    frame(&mut a, &ctx, vec![Event::PointerMoved(outside)]);
    for pressed in [true, false] {
        frame(
            &mut a,
            &ctx,
            vec![pointer(outside, pressed, Modifiers::NONE)],
        );
    }
    assert!(a.panel_popover_open(&kernel));
    assert!(!a.panel_popover_open(&PopPanel::Toolbox));
    // Its line closes it.
    a.execute(&kernel.line());
    assert!(!a.panel_popover_open(&kernel));
    // Turning off the kit dismisses even its pinned popovers (UIC-65).
    a.execute(&kernel.line());
    a.panel_popovers.active.as_mut().unwrap().pinned = true;
    a.execute("operandi.panel.popover panel:timeline");
    kit_panel::forget_kit("popover_kit");
    frame(&mut a, &ctx, vec![]);
    assert!(!a.panel_popover_open(&kernel));
}

/// Jason, 2026-12-22: the Toolbox popover is always the full Open view,
/// whatever mode the docked bar is in, and drawing it leaves the docked
/// bar's mode and its strip alone.
#[test]
fn toolbox_popover_is_full_whatever_the_docked_mode() {
    use crate::toolbar_mode::ToolbarMode;
    for mode in [ToolbarMode::Compact, ToolbarMode::Collapsed] {
        let mut a = box_app();
        let ctx = Context::default();
        let at = pos2(600., 400.);
        a.set_toolbar_mode(mode);
        frame(&mut a, &ctx, vec![Event::PointerMoved(at)]);
        frame(&mut a, &ctx, vec![]);
        let strip = a.toolbar.strip_rect;
        a.execute("operandi.panel.popover panel:toolbox");
        frame(&mut a, &ctx, vec![]);
        frame(&mut a, &ctx, vec![]);
        let rect = a.panel_popovers.active.as_ref().unwrap().rect.unwrap();
        let transform = a.toolbox_rects.get(Tool::Transform.label()).copied();
        assert!(
            transform.is_some_and(|r| rect.contains(r.center())),
            "{mode:?}: the popover shows Open's shared rows: {transform:?} in {rect:?}"
        );
        assert_eq!(a.toolbar_mode(), mode, "the docked bar keeps its mode");
        assert_eq!(
            a.toolbar.strip_rect, strip,
            "{mode:?}: the docked strip stays"
        );
    }
}
