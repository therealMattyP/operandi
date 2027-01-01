//! The tool bar's button looks in Compact and Collapsed (the maintainer,
//! 2026-11-30; TMB-03, TMB-11, TMB-21): Icons only, Icons + Text or Text
//! only, set per layout with `operandi.toolbox.buttons`.
use crate::tests::draw;
use crate::toolbar_mode::{BarButtons, ToolbarMode};
use crate::*;
use operandi_layout::{Pane, WindowLayout};

const SIZE: Vec2 = vec2(1440., 900.);

/// The shipped Model layout in a fresh data folder, with a box.
fn model() -> (Operandi, Context) {
    let root = crate::layouts_tests::data_root();
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&root, &ctx);
    a.activate(Tool::Box);
    a.run(Command::Preview(Parameters {
        size: DVec3::splat(2.),
        ..Default::default()
    }));
    a.run(Command::Apply);
    a.run(Command::Drop);
    idle(&mut a, &ctx);
    (a, ctx)
}

fn idle(a: &mut Operandi, ctx: &Context) -> egui::FullOutput {
    draw(a, ctx, SIZE, vec![]);
    draw(a, ctx, SIZE, vec![]);
    draw(a, ctx, SIZE, vec![])
}

fn leaf(a: &Operandi, pane: Pane) -> Rect {
    let tiles = &a.views.main.tiles;
    tiles.rect(tiles.find_pane(&pane).unwrap()).unwrap()
}

/// Icons (textured shapes) drawn inside `rect`.
fn icons_in(out: &egui::FullOutput, rect: Rect) -> usize {
    out.shapes
        .iter()
        .filter(|c| match &c.shape {
            egui::Shape::Mesh(m) => {
                m.texture_id != egui::TextureId::default()
                    && rect.expand(1.).contains_rect(m.calc_bounds())
            }
            _ => false,
        })
        .count()
}

/// Whether `name` is drawn as text anywhere this frame.
fn drawn(out: &egui::FullOutput, name: &str) -> bool {
    format!("{:?}", out.shapes).contains(&format!("\"{name}\""))
}

/// The looks with one tool to a row.
const LOOKS: [BarButtons; 3] = [BarButtons::Icons, BarButtons::IconsText, BarButtons::Text];

#[test]
fn the_defaults_are_today_s_looks_and_write_nothing() {
    let (a, _ctx) = model();
    assert_eq!(a.bar_buttons(ToolbarMode::Compact), Some(BarButtons::Icons));
    assert_eq!(
        a.bar_buttons(ToolbarMode::Collapsed),
        Some(BarButtons::IconsText)
    );
    assert_eq!(
        a.bar_buttons(ToolbarMode::Open),
        None,
        "Open keeps its forms'"
    );
    assert!(
        a.line_state("operandi.toolbox.buttons compact icons")
            .unwrap()
            .on
    );
    assert!(
        a.line_state("operandi.toolbox.buttons collapsed both")
            .unwrap()
            .on
    );
    assert!(
        !a.line_state("operandi.toolbox.buttons compact text")
            .unwrap()
            .on
    );
    let saved = a.capture_layout().unwrap();
    assert_eq!(saved.compact_buttons, None);
    assert_eq!(saved.collapsed_buttons, None);
    assert!(!saved.to_json().contains("_buttons"));
}

#[test]
fn compact_draws_each_look() {
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    for look in LOOKS {
        a.execute(&format!("operandi.toolbox.buttons compact {}", look.word()));
        assert_eq!(
            a.bar_buttons(ToolbarMode::Compact),
            Some(look),
            "{}",
            a.status
        );
        // The column takes its fitted width the frame after it is measured.
        idle(&mut a, &ctx);
        let out = idle(&mut a, &ctx);
        let tools = leaf(&a, Pane::Toolbox);
        let cube = a.toolbox_rects["Cylinder"];
        assert!(tools.expand(1.).contains_rect(cube), "{look:?}: {cube:?}");
        let icons = icons_in(&out, cube);
        let named = drawn(&out, "Cylinder");
        let icon_cell = crate::toolbar_mode::compact_width();
        match look {
            BarButtons::Rows => unreachable!("not one tool to a row"),
            BarButtons::Icons => {
                assert!(
                    (tools.width() - icon_cell - crate::toolbar_mode::INNER_STRIP_WIDTH).abs()
                        < 1.5,
                    "{tools:?}"
                );
                assert!(icons > 0, "the icon shows");
                assert!(!named, "the name is only in the tooltip");
            }
            BarButtons::IconsText | BarButtons::Text => {
                // Sized to fit the names (the maintainer, 2026-11-30).
                let fit = a.compact_bar_width();
                assert!(fit > icon_cell + 40., "{look:?}: {fit}");
                assert!(
                    (tools.width() - fit).abs() < 1.5,
                    "{look:?}: {tools:?} vs {fit}"
                );
                assert!(named, "{look:?}: the name shows");
                assert_eq!(icons > 0, look == BarButtons::IconsText, "{look:?}: icons");
                // One button to a row, across the column.
                let sphere = a.toolbox_rects["Sphere"];
                assert!(sphere.top() >= a.toolbox_rects["Cube"].bottom() - 0.5);
                assert!(
                    cube.width()
                        > fit
                            - crate::toolbar_mode::INNER_STRIP_WIDTH
                            - 2. * crate::toolbox::DOCK_PANEL_INSET
                            - 2.
                );
            }
        }
    }
}

#[test]
fn compact_s_fitted_column_shows_every_name_whole() {
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    a.execute("operandi.toolbox.buttons compact text");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    // "Snaps and Precision" is the Main tab's longest name.
    let font = FontId::proportional(crate::typography::STANDARD_SIZE);
    let name = ctx
        .fonts_mut(|f| f.layout_no_wrap("Snaps and Precision".into(), font, Color32::WHITE))
        .size()
        .x;
    assert!(tools.width() > name + 8., "{tools:?} vs {name}");
    // Back to icons: one cell again.
    a.execute("operandi.toolbox.buttons compact icons");
    idle(&mut a, &ctx);
    let tools = leaf(&a, Pane::Toolbox);
    assert!(
        (tools.width()
            - (crate::toolbar_mode::compact_width() + crate::toolbar_mode::INNER_STRIP_WIDTH))
            .abs()
            < 1.5
    );
}

#[test]
fn the_collapsed_pop_out_draws_each_look_one_tool_per_row() {
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode collapsed");
    idle(&mut a, &ctx);
    let open = a.toolbar.popout_width.expect("Open's width");
    for look in LOOKS {
        a.execute(&format!(
            "operandi.toolbox.buttons collapsed {}",
            look.word()
        ));
        assert_eq!(a.bar_buttons(ToolbarMode::Collapsed), Some(look));
        let tab = a.toolbox_rects["Category Main"].center();
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(tab)]);
        idle(&mut a, &ctx);
        let out = idle(&mut a, &ctx);
        let flyout = a.toolbar.flyout_rect.expect("the pop-out");
        let cube = a.toolbox_rects["Cylinder"];
        assert!(
            flyout.contains_rect(cube),
            "{look:?}: {cube:?} in {flyout:?}"
        );
        // One tool per row in every look (TMB-11).
        let sphere = a.toolbox_rects["Sphere"];
        assert!(
            sphere.top() >= a.toolbox_rects["Cube"].bottom() - 0.5,
            "{look:?}: a row each"
        );
        let icons = icons_in(&out, cube);
        let named = drawn(&out, "Cylinder");
        match look {
            BarButtons::Rows => unreachable!("not one tool to a row"),
            BarButtons::Icons => {
                let cell = crate::toolbar_mode::compact_width();
                assert!((flyout.width() - cell).abs() < 1., "{flyout:?}");
                assert!(icons > 0 && !named);
            }
            BarButtons::IconsText | BarButtons::Text => {
                // Fitted to the longest name (Sylvain, 2026-12-02).
                let fit = a.collapsed_list_width(&ctx);
                assert!((flyout.width() - fit).abs() < 1., "{look:?}: {flyout:?}");
                assert!(flyout.width() < open, "{look:?}: {flyout:?}");
                assert!(named, "{look:?}: the name shows");
                assert_eq!(icons > 0, look == BarButtons::IconsText, "{look:?}");
                assert!(
                    a.toolbox_rects
                        .get("Primitives")
                        .is_some_and(|h| flyout.contains_rect(*h)),
                    "{look:?}: the group headers show"
                );
            }
        }
    }
}

#[test]
fn the_looks_are_saved_with_the_layout_and_old_files_get_the_defaults() {
    // TMB-21, TMB-22: next to the mode.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.buttons compact text");
    a.execute("operandi.toolbox.buttons collapsed icons");
    idle(&mut a, &ctx);
    let saved = a.capture_layout().unwrap();
    assert_eq!(saved.compact_buttons.as_deref(), Some("text"));
    assert_eq!(saved.collapsed_buttons.as_deref(), Some("icons"));
    let text = saved.to_json();
    let (mut b, ctx2) = model();
    b.apply_layout_doc(&WindowLayout::from_json(&text).unwrap())
        .unwrap();
    idle(&mut b, &ctx2);
    assert_eq!(b.bar_buttons(ToolbarMode::Compact), Some(BarButtons::Text));
    assert_eq!(
        b.bar_buttons(ToolbarMode::Collapsed),
        Some(BarButtons::Icons)
    );
    assert!(saved.same_as(&b.capture_layout().unwrap()));
    // A file without them, or with a word this build doesn't know.
    let mut old = saved.clone();
    old.compact_buttons = None;
    old.collapsed_buttons = Some("sparkles".into());
    b.apply_layout_doc(&old).unwrap();
    assert_eq!(b.bar_buttons(ToolbarMode::Compact), Some(BarButtons::Icons));
    assert_eq!(
        b.bar_buttons(ToolbarMode::Collapsed),
        Some(BarButtons::IconsText)
    );
}

#[test]
fn a_wrong_mode_or_style_changes_nothing() {
    let (mut a, _ctx) = model();
    for line in [
        "operandi.toolbox.buttons open text",
        "operandi.toolbox.buttons compact sparkles",
        "operandi.toolbox.buttons compact",
        // One icon wide: Compact can't have Open's rows.
        "operandi.toolbox.buttons compact rows",
    ] {
        a.execute(line);
        assert_eq!(
            a.bar_buttons(ToolbarMode::Compact),
            Some(BarButtons::Icons),
            "{line}"
        );
        assert_eq!(
            a.bar_buttons(ToolbarMode::Collapsed),
            Some(BarButtons::IconsText),
            "{line}"
        );
    }
    // The labels the Form Editor shows read too.
    assert_eq!(
        BarButtons::named("Icons + Text"),
        Some(BarButtons::IconsText)
    );
    assert_eq!(BarButtons::named("text only"), Some(BarButtons::Text));
}

#[test]
fn changing_the_look_keeps_the_mode_tool_and_tab() {
    // TMB-05: only how the bar looks changes.
    let (mut a, ctx) = model();
    a.execute("operandi.toolbox.mode compact");
    a.category = crate::toolbox::Category::Edge;
    idle(&mut a, &ctx);
    a.execute("operandi.toolbox.buttons compact both");
    idle(&mut a, &ctx);
    assert_eq!(a.toolbar_mode(), ToolbarMode::Compact);
    assert_eq!(a.shown_category(), Some(crate::toolbox::Category::Edge));
}
