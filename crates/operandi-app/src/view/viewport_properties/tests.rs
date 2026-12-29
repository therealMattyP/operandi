//! Tests for the Viewport Properties panel.
use super::*;
use crate::tests::{box_app, draw, key, pointer};
use viewport_buttons::Corner;

const SIZE: Vec2 = vec2(1440., 900.);
const SHORT_WINDOW: Vec2 = vec2(1050., 320.);

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![]);
}

fn settle(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        draw(a, ctx, SIZE, vec![]);
    }
}

/// operandi.view3d.matcap sets the active view's matcap by
/// built-in name or image file, `?` reads it back, and the Matcap rows
/// run it (UIC-164/165).
#[test]
fn matcap_command_sets_and_reads_the_views_matcap() {
    use crate::matcap::Choice;
    let mut a = box_app();
    assert_eq!(a.display.settings.drawing.matcap, Choice::default());
    a.execute("operandi.view3d.matcap name:fullmetal");
    assert_eq!(a.display.settings.drawing.matcap, Choice::BuiltIn(6));
    a.execute("operandi.view3d.matcap ?");
    assert_eq!(a.status, "name:fullmetal");
    a.execute("operandi.view3d.matcap name:{Ceramic Lightbulb} bgmesh:1");
    assert_eq!(a.display.settings.drawing.matcap, Choice::BuiltIn(4));
    a.execute("operandi.view3d.matcap name:nope");
    assert!(a.status.starts_with("No matcap nope"), "{}", a.status);
    assert_eq!(a.display.settings.drawing.matcap, Choice::BuiltIn(4));
    // A missing file changes nothing; a real one becomes the matcap.
    a.execute("operandi.view3d.matcap name:custom image:/no/such/matcap.png");
    assert_eq!(a.display.settings.drawing.matcap, Choice::BuiltIn(4));
    let dir = std::env::temp_dir().join(format!("operandi matcap {}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("ball.png");
    image::RgbImage::from_pixel(8, 8, image::Rgb([10, 200, 10]))
        .save(&file)
        .unwrap();
    a.execute(&format!(
        "operandi.view3d.matcap name:custom image:{{{}}}",
        file.display()
    ));
    assert_eq!(a.display.settings.drawing.matcap, Choice::custom(&file));
    a.execute("operandi.view3d.matcap ?");
    assert_eq!(
        a.status,
        format!("name:custom image:{{{}}}", file.display())
    );
    std::fs::remove_dir_all(dir).ok();
    // The rows' lines.
    let mut values = Values::default();
    values.set(key::MATCAP, Value::Choice(2));
    values.set(key::MATCAP_IMAGE, Value::Text(String::new()));
    assert_eq!(
        matcap_line(&values, key::MATCAP).as_deref(),
        Some("operandi.view3d.matcap name:pearl")
    );
    assert_eq!(matcap_line(&values, key::MATCAP_IMAGE), None);
    assert_eq!(
        matcap_line(&values, key::MATCAP_LOAD).as_deref(),
        Some("operandi.view3d.matcap name:custom")
    );
    assert!(operandi_core::command_registry::find_line("operandi.view3d.matcap ?").is_some());
    // MC-05: a library matcap sits in a Library submenu by its folder
    // and runs as a custom image by its path.
    let library = vec![operandi_core::preset::library::FoundMatcap {
        group: "Metal".into(),
        name: "Gold".into(),
        path: "/lib/Matcaps/Metal/Gold.png".into(),
    }];
    let names = matcap_names_in(&library);
    let n = crate::matcap::BUILT_IN.len();
    assert_eq!(names[n], "Library ▸ Metal ▸ Gold");
    assert_eq!(names[n + 1], "Custom Image");
    values.set(key::MATCAP, Value::Choice(n));
    assert_eq!(
        matcap_line_in(&values, key::MATCAP, &library).as_deref(),
        Some("operandi.view3d.matcap name:custom image:/lib/Matcaps/Metal/Gold.png")
    );
    // MC-06: all:1 sets every 3D view (a bad value is refused).
    a.execute("operandi.view3d.matcap name:pearl all:maybe");
    assert!(a.status.contains("all"), "{}", a.status);
}

/// Reflection is called Matcap now (Jason, 2026-11-10); scripts that
/// say Reflection keep working.
#[test]
fn matcap_style_answers_to_its_old_name() {
    let mut a = box_app();
    a.execute("view3d.shadingStyle Reflection");
    assert_eq!(
        a.display.settings.active.style,
        Style::Reflection,
        "{}",
        a.status
    );
    a.execute("view3d.shadingStyle ?");
    assert_eq!(a.status, "Matcap");
    a.execute("view3d.shadingStyle Shaded");
    a.execute("view3d.shadingStyle Matcap");
    assert_eq!(a.display.settings.active.style, Style::Reflection);
    assert_eq!(Style::Reflection.label(), "Matcap");
}

fn two_views() -> (Operandi, Context) {
    let mut a = box_app();
    a.camera.view = View::Perspective;
    let ctx = Context::default();
    a.split_view();
    // Split View makes the new (right) view active; these checks start
    // from the first.
    a.activate_view(0);
    a.camera.view = View::Top;
    settle(&mut a, &ctx);
    (a, ctx)
}

fn press_o(a: &mut Operandi, ctx: &Context, over: Pos2) {
    press_o_in(a, ctx, over, SIZE);
}

fn press_o_in(a: &mut Operandi, ctx: &Context, over: Pos2, size: Vec2) {
    let o = |pressed| Event::Key {
        key: Key::O,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    draw(
        a,
        ctx,
        size,
        vec![Event::PointerMoved(over), o(true), o(false)],
    );
    draw(a, ctx, size, vec![]);
}

fn short_properties(tab: Tab) -> (Operandi, Context) {
    let mut a = box_app();
    let ctx = Context::default();
    for _ in 0..3 {
        draw(&mut a, &ctx, SHORT_WINDOW, vec![]);
    }
    a.corner.properties.tab = tab;
    let over = a.corner.areas[&a.active_view].center();
    press_o_in(&mut a, &ctx, over, SHORT_WINDOW);
    for _ in 0..3 {
        draw(&mut a, &ctx, SHORT_WINDOW, vec![]);
    }
    (a, ctx)
}

fn wheel(a: &mut Operandi, ctx: &Context, at: Pos2, delta: f32) -> egui::FullOutput {
    draw(
        a,
        ctx,
        SHORT_WINDOW,
        vec![
            Event::PointerMoved(at),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., delta),
                modifiers: Modifiers::NONE,
            },
        ],
    );
    for _ in 0..8 {
        draw(a, ctx, SHORT_WINDOW, vec![]);
    }
    draw(a, ctx, SHORT_WINDOW, vec![])
}

#[test]
fn short_viewport_settings_scroll_wheel_and_drag_without_a_scrollbar() {
    let (mut a, ctx) = short_properties(Tab::Visibility);
    let panel = a.corner.popover_rect.unwrap();
    let last = a.corner.properties.rows[key::SMOOTHING];
    assert!(!panel.contains(last.center()), "fixture must overflow");
    let track_color = Color32::from_rgb(255, 0, 255);
    ctx.style_mut(|style| {
        style.spacing.scroll = egui::style::ScrollStyle::solid();
        style.visuals.extreme_bg_color = track_color;
    });
    let gutter = panel.left() + 12.;
    let output = wheel(&mut a, &ctx, pos2(gutter, panel.center().y), -1600.);
    let last = a.corner.properties.rows[key::SMOOTHING];
    assert!(
        panel.contains_rect(last),
        "wheel must reveal the last row: {last:?}"
    );
    assert!(
        output.shapes.iter().all(|shape| !matches!(
            &shape.shape,
            Shape::Rect(rect) if rect.fill == track_color && panel.contains_rect(rect.rect)
        )),
        "viewport settings painted a scrollbar"
    );

    let start = pos2(gutter, panel.center().y - 12.);
    let end = start + vec2(0., 78.);
    for event in [
        Event::PointerMoved(start),
        pointer(start, true, Modifiers::NONE),
        Event::PointerMoved(start + vec2(0., 12.)),
        Event::PointerMoved(end),
        pointer(end, false, Modifiers::NONE),
    ] {
        draw(&mut a, &ctx, SHORT_WINDOW, vec![event]);
    }
    assert!(a.corner.properties.rows[key::SMOOTHING].top() > last.top() + 20.);
    assert_eq!(
        a.corner.popover_rect,
        Some(panel),
        "drag scrolls the contents"
    );
}

#[test]
fn short_viewport_settings_scroll_to_the_last_tab() {
    let (mut a, ctx) = short_properties(Tab::Drawing);
    let panel = a.corner.popover_rect.unwrap();
    let first_tab = "tab Drawing and Control";
    let last_tab = if operandi_cycles::available() {
        "tab Cycles Options"
    } else {
        "tab Inactive Meshes"
    };
    let first = a.corner.properties.rows[first_tab].center();
    assert!(!panel.contains(a.corner.properties.rows[last_tab].center()));
    wheel(&mut a, &ctx, first, -1200.);
    let last = a.corner.properties.rows[last_tab].center();
    assert!(
        panel.contains(last),
        "wheel must reveal {last_tab}: {last:?}"
    );
    for event in [
        Event::PointerMoved(last),
        pointer(last, true, Modifiers::NONE),
        pointer(last, false, Modifiers::NONE),
    ] {
        draw(&mut a, &ctx, SHORT_WINDOW, vec![event]);
    }
    assert_eq!(
        a.corner.properties.tab,
        if operandi_cycles::available() {
            Tab::Cycles
        } else {
            Tab::Inactive
        }
    );
}

fn title(a: &Operandi, out: &egui::FullOutput) -> Option<String> {
    let _ = a;
    out.shapes.iter().find_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.job.text.starts_with("Viewport Properties:") => {
            Some(t.galley.job.text.clone())
        }
        _ => None,
    })
}

/// #213 (alexus2alexus2): opened low in the window, the panel used to be
/// cut to the room under the pointer and scrolled a few points; centred,
/// it gets the window's height and is as tall wherever it opens.
#[test]
fn the_panel_is_as_tall_wherever_o_opens_it() {
    let (mut a, ctx) = two_views();
    let view = a.corner.areas[&0];
    let mut heights = Vec::new();
    for at in [
        pos2(view.center().x, view.top() + 60.),
        pos2(view.center().x, view.bottom() - 60.),
    ] {
        press_o(&mut a, &ctx, at);
        draw(&mut a, &ctx, SIZE, vec![]);
        heights.push(a.corner.popover_rect.expect("shown").height());
        a.close_view_properties();
        draw(&mut a, &ctx, SIZE, vec![]);
    }
    assert!(
        (heights[0] - heights[1]).abs() < 1.,
        "opened high {} vs low {}",
        heights[0],
        heights[1]
    );
}

/// With room to spare every tab opens tall enough for its last row: the
/// Visibility tab used to cut off its last one.
#[test]
fn every_tab_opens_showing_its_last_row() {
    const TALL: Vec2 = vec2(1400., 1400.);
    let mut a = box_app();
    let ctx = Context::default();
    for _ in 0..3 {
        draw(&mut a, &ctx, TALL, vec![]);
    }
    for tab in Tab::ALL {
        a.corner.properties.tab = tab;
        let over = a.corner.areas[&a.active_view].center();
        press_o_in(&mut a, &ctx, over, TALL);
        for _ in 0..3 {
            draw(&mut a, &ctx, TALL, vec![]);
        }
        let panel = a.corner.popover_rect.expect("shown");
        let last = a
            .corner
            .properties
            .rows
            .iter()
            .filter(|(k, _)| !k.starts_with("tab "))
            .map(|(_, rect)| rect.bottom())
            .fold(0., f32::max);
        assert!(
            last <= panel.bottom(),
            "{tab:?}: last row ends at {last}, the panel at {}",
            panel.bottom()
        );
        a.close_view_properties();
        draw(&mut a, &ctx, TALL, vec![]);
    }
}

/// GS-45: Displacements is on to start with, sits above Mesh Smoothing and
/// is this view's own setting.
#[test]
fn displacements_starts_on_above_mesh_smoothing() {
    let rows: Vec<String> = all_rows(&panel_tabs(false, &[]))
        .into_iter()
        .map(|r| r.key)
        .collect();
    let at = |k: &str| rows.iter().position(|r| r == k).expect("row");
    assert_eq!(at(key::DISPLACEMENTS) + 1, at(key::SMOOTHING));
    let mut settings = view_display::Settings::default();
    assert!(settings.drawing.displacements);
    edit(&mut settings, key::DISPLACEMENTS, Value::Bool(false));
    assert!(!settings.drawing.displacements);
}

/// GS-44, GS-45: the new rows' places and starting values, and that each is
/// the view's own.
#[test]
fn material_switches_and_marks_sit_and_start_as_measured() {
    let rows: Vec<String> = all_rows(&panel_tabs(false, &[]))
        .into_iter()
        .map(|r| r.key)
        .collect();
    let at = |k: &str| rows.iter().position(|r| r == k).expect("row");
    assert_eq!(
        rows[at(key::DISPLACEMENTS)..][..4],
        [
            key::DISPLACEMENTS,
            key::SMOOTHING,
            key::USE_SHADER_TREE,
            key::USE_TEXTURE
        ]
    );
    assert_eq!(
        rows[at(key::TEXTURE_LOCATORS)..][..3],
        [key::TEXTURE_LOCATORS, key::PIVOTS, key::CENTERS]
    );
    let mut settings = view_display::Settings::default();
    let start = settings.drawing;
    assert!(start.use_shader_tree && start.use_texture);
    assert_eq!((start.pivots, start.centers), Default::default());
    edit(&mut settings, key::USE_SHADER_TREE, Value::Bool(false));
    edit(&mut settings, key::USE_TEXTURE, Value::Bool(false));
    edit(&mut settings, key::PIVOTS, Value::Choice(1));
    edit(&mut settings, key::CENTERS, Value::Choice(2));
    let set = settings.drawing;
    assert!(!set.use_shader_tree && !set.use_texture);
    assert_eq!(
        (set.pivots, set.centers),
        (
            view_display::MarkShow::Selected,
            view_display::MarkShow::All
        )
    );
    let saved = serde_json::to_value(settings).unwrap();
    let back: view_display::Settings = serde_json::from_value(saved.clone()).unwrap();
    assert_eq!(back.drawing, set);
    // A view saved before these settings opens with their starting values.
    let mut old = saved;
    let drawing = old["drawing"].as_object_mut().unwrap();
    for k in ["use_shader_tree", "use_texture", "pivots", "centers"] {
        drawing.remove(k).expect("saved by name");
    }
    let old: view_display::Settings = serde_json::from_value(old).unwrap();
    assert!(old.drawing.use_shader_tree && old.drawing.use_texture);
    assert_eq!(
        (old.drawing.pivots, old.drawing.centers),
        Default::default()
    );
}

#[test]
fn o_opens_centred_and_stays_until_an_outside_click() {
    // VP-10..19, VP-10..19, VP-10..19.
    let (mut a, ctx) = two_views();
    let over = a.corner.areas[&0].center();
    press_o(&mut a, &ctx, over);
    assert_eq!(a.corner.properties.view, Some(0));
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(title(&a, &out).as_deref(), Some("Viewport Properties: Top"));
    let panel = a.corner.popover_rect.expect("shown");
    assert!(panel.contains(over), "the pointer starts inside: {panel:?}");
    // #212: centred on the pointer, not hung from its top-left corner.
    assert!(
        (panel.center().x - over.x).abs() < 1.,
        "{panel:?} centred on {over:?}"
    );
    // Hovering outside never dismisses the default popover.
    let edge = pos2(panel.right() + 5., panel.center().y);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(edge)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.corner.properties.view, Some(0));
    let away = pos2(panel.right() + 40., panel.center().y);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(away)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.corner.properties.view, Some(0));
    click(&mut a, &ctx, edge);
    assert_eq!(a.corner.properties.view, None);
}

#[test]
fn o_near_the_bottom_right_corner_nudges_the_panel_on_screen() {
    let (mut a, ctx) = two_views();
    let corner = a.corner.areas[&1].right_bottom() - vec2(20., 20.);
    press_o(&mut a, &ctx, corner);
    draw(&mut a, &ctx, SIZE, vec![]);
    let panel = a.corner.popover_rect.expect("shown");
    assert!(
        panel.right() <= SIZE.x + 0.5 && panel.bottom() <= SIZE.y + 0.5,
        "{panel:?}"
    );
}

#[test]
fn the_gear_hangs_it_under_itself_and_esc_closes_it() {
    let (mut a, ctx) = two_views();
    let gear = a.corner.rects[&(0, Corner::Properties)];
    click(&mut a, &ctx, gear.center());
    assert_eq!(a.corner.properties.view, Some(0));
    let panel = a.corner.popover_rect.expect("shown");
    assert!(panel.top() >= gear.bottom() - 1., "under the gear");
    assert!((panel.right() - gear.right()).abs() < 12.);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.corner.properties.view, None);
    // The gear again (twice) opens and closes it.
    click(&mut a, &ctx, gear.center());
    assert_eq!(a.corner.properties.view, Some(0));
    click(&mut a, &ctx, gear.center());
    assert_eq!(a.corner.properties.view, None);
}

#[test]
fn pinned_it_stays_drags_retargets_and_comes_back_after_relaunch() {
    // VP-10..19.
    let (mut a, ctx) = two_views();
    let over = a.corner.areas[&0].center();
    press_o(&mut a, &ctx, over);
    a.corner.properties.tab = Tab::Inactive;
    settle(&mut a, &ctx);
    let panel = a.corner.popover_rect.expect("shown");
    let pin = pos2(panel.right() - 8. - 9., panel.top() + 8. + 10.);
    click(&mut a, &ctx, pin);
    assert!(a.corner.properties.pinned, "the circle pins it");
    // Far away, it stays, and the view gets the keys again.
    let away = a.corner.areas[&1].center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(away)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.corner.properties.view, Some(0));
    assert!(!a.corner.properties.owns_input());
    // Drag the title bar.
    let grab = pos2(panel.center().x - 60., panel.top() + 8. + 10.);
    let before = a.corner.popover_rect.unwrap().min;
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(grab)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(grab, true, Modifiers::NONE)],
    );
    for dy in [10., 30., 60.] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(grab + vec2(-20., dy))],
        );
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(grab + vec2(-20., 60.), false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    let moved = a.corner.popover_rect.unwrap().min;
    assert!(
        (moved - before - vec2(-20., 60.)).length() < 2.,
        "{before:?} → {moved:?}"
    );
    // O over the other view retargets the one panel, which stays put.
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(away)]);
    press_o(&mut a, &ctx, away);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.corner.properties.view, Some(1));
    assert_eq!(
        title(&a, &out).as_deref(),
        Some("Viewport Properties: Perspective")
    );
    assert!((a.corner.popover_rect.unwrap().min - moved).length() < 1.);
    // Relaunch: pinned, same place, same tab, same view.
    a.persist_layout(&ctx);
    let mut b = box_app();
    b.environment = a.environment.clone();
    b.start_layouts();
    b.load_view_properties();
    assert!(b.corner.properties.pinned);
    assert_eq!(b.corner.properties.view, Some(1));
    assert_eq!(b.corner.properties.tab, Tab::Inactive);
    let at = b.corner.properties.at.unwrap();
    assert!((at - moved).length() < 1., "{at:?} {moved:?}");
    // The circle on a pinned panel closes it.
    let panel = a.corner.popover_rect.unwrap();
    let pin = pos2(panel.right() - 8. - 9., panel.top() + 8. + 10.);
    click(&mut a, &ctx, pin);
    assert_eq!(a.corner.properties.view, None);
    assert!(!a.corner.properties.pinned);
}

#[test]
fn dragging_the_title_bar_pins_and_moves_it() {
    // #60 (Leo): an unpinned panel's title-bar drag did nothing; a
    // drag now pins it where it is dropped, as the circle would.
    let (mut a, ctx) = two_views();
    let over = a.corner.areas[&0].center();
    press_o(&mut a, &ctx, over);
    settle(&mut a, &ctx);
    assert!(!a.corner.properties.pinned);
    let panel = a.corner.popover_rect.expect("shown");
    let grab = pos2(panel.center().x - 60., panel.top() + 8. + 10.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(grab)]);
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(grab, true, Modifiers::NONE)],
    );
    for dy in [10., 30., 60.] {
        draw(
            &mut a,
            &ctx,
            SIZE,
            vec![Event::PointerMoved(grab + vec2(-20., dy))],
        );
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(grab + vec2(-20., 60.), false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.corner.properties.pinned, "the drag pinned it");
    let moved = a.corner.popover_rect.expect("still open").min;
    assert!(
        (moved - panel.min - vec2(-20., 60.)).length() < 2.,
        "{:?} → {moved:?}",
        panel.min
    );
}

#[test]
fn renderer_options_live_in_viewport_properties_instead_of_the_display_menu() {
    let (mut a, ctx) = two_views();
    ctx.enable_accesskit();
    let find_button = |a: &mut Operandi, label: &str| {
        let platform = draw(a, &ctx, SIZE, vec![]).platform_output;
        platform
            .accesskit_update
            .unwrap()
            .nodes
            .into_iter()
            .filter(|(_, node)| node.label() == Some(label))
            .filter_map(|(_, node)| node.bounds())
            .max_by(|left, right| left.x0.total_cmp(&right.x0))
            .map(|bounds| {
                Rect::from_min_max(
                    pos2(bounds.x0 as f32, bounds.y0 as f32),
                    pos2(bounds.x1 as f32, bounds.y1 as f32),
                )
                .center()
            })
            .unwrap_or_else(|| panic!("Missing button {label}"))
    };
    let right_display = a.displays[&1].clone();
    let display_button = find_button(&mut a, right_display.menu_label());
    click(&mut a, &ctx, display_button);
    let output = draw(&mut a, &ctx, SIZE, vec![]);
    assert!(Popup::is_any_open(&ctx));
    assert!(output.shapes.iter().all(|shape| !matches!(
        &shape.shape,
        Shape::Text(text) if text.galley.text().contains("Viewport Settings")
    )));
    assert_eq!(a.displays[&1].settings, right_display.settings);
}

#[test]
fn o_shows_advanced_and_cycles_options_without_switching_the_view_renderer() {
    let mut a = box_app();
    let ctx = Context::default();
    settle(&mut a, &ctx);
    let view = a.active_view;
    let settings = a.displays[&view].settings;
    let at = a.corner.areas[&view].center();
    press_o(&mut a, &ctx, at);
    settle(&mut a, &ctx);
    let advanced_tab = "tab Lux Options";
    let cycles_tab = "tab Cycles Options";
    let advanced = a.corner.properties.rows[advanced_tab].center();
    assert_eq!(
        a.corner.properties.rows.contains_key(cycles_tab),
        operandi_cycles::available(),
    );
    click(&mut a, &ctx, advanced);
    settle(&mut a, &ctx);
    assert_eq!(a.corner.properties.view, Some(view));
    assert_eq!(a.corner.properties.tab, Tab::Advanced);
    assert!(a.corner.properties.rows.contains_key("advanced_detail"));
    if operandi_cycles::available() {
        let cycles = a.corner.properties.rows[cycles_tab].center();
        click(&mut a, &ctx, cycles);
        settle(&mut a, &ctx);
        let output = draw(&mut a, &ctx, SIZE, vec![]);
        assert!(a.cycles_options_open());
        assert!(a.corner.properties.rows.contains_key(advanced_tab));
        assert!(output.shapes.iter().any(|shape| matches!(
            &shape.shape,
            Shape::Text(text) if text.galley.text() == "Samples"
        )));
        assert!(!a.corner.properties.rows.contains_key("advanced_detail"));
    }
    assert!(!a.cycles_on(view));
    assert_eq!(a.displays[&view].settings, settings);
}

#[test]
fn closing_the_target_view_closes_even_a_pinned_panel() {
    let (mut a, ctx) = two_views();
    a.toggle_view_properties(1, None);
    a.corner.properties.pinned = true;
    a.corner.properties.at = Some(pos2(300., 200.));
    settle(&mut a, &ctx);
    assert_eq!(a.corner.properties.view, Some(1));
    a.close_view(1);
    settle(&mut a, &ctx);
    assert_eq!(a.corner.properties.view, None);
    assert!(!a.corner.properties.pinned);
}

#[test]
fn saved_folds_from_before_the_pin_load() {
    let old = r#"["Visibility/Item Visibility"]"#;
    let state = SavedState::parse(old).unwrap();
    assert!(state.collapsed.contains("Visibility/Item Visibility"));
    assert_eq!((state.tab, state.pinned), (Tab::Drawing, None));
    let new = SavedState {
        tab: Tab::Active,
        pinned: Some(Pinned {
            view: 2,
            at: [10., 20.],
        }),
        ..state
    };
    let text = serde_json::to_string(&new).unwrap();
    assert_eq!(SavedState::parse(&text), Some(new));
}

/// Settings of the view, through the panel's rows, as a user edits them.
fn edit(settings: &mut view_display::Settings, k: &str, value: Value) {
    let tabs = panel_tabs(false, &[]);
    let rows = all_rows(&tabs);
    let mut values = panel_values(&rows, settings, Some(View::Top), false);
    values.set(k, value);
    apply_value(settings, &values, k, false);
}

/// Whether row `k` responds for these settings.
fn enabled(settings: &view_display::Settings, k: &str) -> bool {
    let tabs = panel_tabs(false, &[]);
    let rows = all_rows(&tabs);
    let values = panel_values(&rows, settings, Some(View::Top), false);
    values.enabled(rows.iter().find(|r| r.key == k).unwrap())
}

#[test]
fn the_header_style_is_active_shading_style() {
    // VP-30..34: the same setting both ways.
    let mut d = view_display::ViewDisplay::default();
    d.set_style(Style::Cel, false);
    let tabs = panel_tabs(false, &[]);
    let values = panel_values(&all_rows(&tabs), &d.settings, None, false);
    assert_eq!(values.choice("active.style"), style_index(Style::Cel));
    edit(
        &mut d.settings,
        "active.style",
        Value::Choice(style_index(Style::Gooch)),
    );
    assert_eq!(d.menu_label(), "Gooch");
    assert_eq!(
        d.settings.inactive.style,
        Style::Default,
        "inactive untouched"
    );
}

#[test]
fn overrides_grey_the_inactive_tab_and_invisible_wins() {
    let mut s = view_display::Settings::default();
    for k in [
        "inactive.style",
        "inactive.overlay",
        "inactive.wire_color",
        "inactive.smooth_shade",
    ] {
        assert!(enabled(&s, k), "{k}");
    }
    edit(&mut s, key::SAME_AS_ACTIVE, Value::Bool(true));
    for k in [
        "inactive.style",
        "inactive.overlay",
        "inactive.opacity",
        "inactive.wire_color",
        "inactive.smooth_shade",
    ] {
        assert!(!enabled(&s, k), "{k} greyed");
    }
    assert!(enabled(&s, key::INVISIBLE), "the other override stays live");
    edit(&mut s, key::INVISIBLE, Value::Bool(true));
    let d = view_display::ViewDisplay {
        settings: s,
        applied: None,
    };
    assert_eq!(d.group(false), None, "Invisible wins over Same as Active");
    // Wireframe greys the overlay rows.
    let mut s = view_display::Settings::default();
    assert!(enabled(&s, "active.overlay") && enabled(&s, "active.opacity"));
    edit(
        &mut s,
        "active.style",
        Value::Choice(style_index(Style::Wireframe)),
    );
    assert!(!enabled(&s, "active.overlay") && !enabled(&s, "active.opacity"));
    assert!(enabled(&s, "active.wire_color"));
}

#[test]
fn wire_colours_follow_the_theme_until_edited() {
    let mut s = view_display::Settings::default();
    let tabs = panel_tabs(false, &[]);
    let values = panel_values(&all_rows(&tabs), &s, None, false);
    assert_eq!(
        encoded(values.colour("inactive.wire_color")),
        rgb(theme::viewport::inactive_wireframe())
    );
    assert_eq!(
        encoded(values.colour("active.wire_color")),
        rgb(theme::viewport::wireframe())
    );
    assert_eq!(s.inactive.wire_color, None);
    edit(
        &mut s,
        "inactive.wire_color",
        Value::Colour(linear([255, 0, 0])),
    );
    assert_eq!(s.inactive.wire_color, Some([255, 0, 0]));
    assert_eq!(s.active.wire_color, None);
    for c in [[0, 0, 0], [1, 2, 3], [128, 64, 200], [255, 255, 255]] {
        assert_eq!(encoded(linear(c)), c, "round trip");
    }
}

#[test]
fn panel_rows_edit_only_the_target_views_settings_and_never_undo() {
    // VP-20..24.
    let (mut a, ctx) = two_views();
    let other = a.corner.areas[&1].center();
    press_o(&mut a, &ctx, other);
    a.corner.properties.tab = Tab::Visibility;
    settle(&mut a, &ctx);
    let history = a.editor.history.undo.len();
    let cameras = a.displays[&1].settings.drawing.cameras;
    let row = a.corner.properties.rows[key::CAMERAS];
    click(&mut a, &ctx, row.center());
    assert_eq!(a.corner.properties.view, Some(1), "stays open");
    assert_eq!(a.displays[&1].settings.drawing.cameras, !cameras);
    assert_eq!(
        a.display.settings.drawing.cameras, cameras,
        "view 0 kept its own"
    );
    assert_eq!(a.editor.history.undo.len(), history, "never an undo step");
    assert_eq!(a.active_view, 0, "the panel's view isn't made active");
}

#[test]
fn last_selected_mesh_stays_active_and_every_selected_one_is_active() {
    // VP-04/05, VP-T8.
    let mut a = box_app();
    a.display.settings.inactive.style = Style::Wireframe;
    let first = a.editor.scene.items[0].id;
    // A scene where no mesh was ever selected: every mesh inactive.
    a.editor.scene.selection.item = None;
    a.editor.scene.selection.also.clear();
    a.editor.scene.last_mesh = Default::default();
    assert_eq!(a.item_look(first).map(|g| g.style), Some(Style::Wireframe));
    a.editor.scene.selection.item = Some(first);
    assert_eq!(a.item_look(first).map(|g| g.style), Some(Style::Default));
    // Deselect everything: the last selected mesh keeps the active look.
    a.editor.dispatch(Command::SelectItem(Some(first))).unwrap();
    a.editor.dispatch(Command::SelectItem(None)).unwrap();
    assert_eq!(a.editor.scene.selection.item, None);
    assert_eq!(a.item_look(first).map(|g| g.style), Some(Style::Default));
    // An item selected after the first one is active too.
    a.editor.scene.selection.item = Some(first + 1000);
    a.editor.scene.selection.also = vec![first].into();
    assert_eq!(a.item_look(first).map(|g| g.style), Some(Style::Default));
    // Whatever the selection mode.
    a.editor.scene.selection.mode = operandi_core::Mode::Vertex;
    assert_eq!(a.item_look(first).map(|g| g.style), Some(Style::Default));
}

#[test]
fn controls_off_still_lets_o_open_it() {
    let (mut a, ctx) = two_views();
    a.displays.get_mut(&1).unwrap().settings.drawing.controls = false;
    settle(&mut a, &ctx);
    assert!(!a.corner.rects.keys().any(|(v, _)| *v == 1), "no buttons");
    let other = a.corner.areas[&1].center();
    press_o(&mut a, &ctx, other);
    assert_eq!(a.corner.properties.view, Some(1));
}

#[test]
fn one_column_two_tabs_built_and_nothing_overlaps() {
    // VP-40..46.
    let (mut a, ctx) = two_views();
    a.toggle_view_properties(0, None);
    for tab in Tab::ALL {
        a.corner.properties.tab = tab;
        settle(&mut a, &ctx);
        let panel = a.corner.popover_rect.expect("shown");
        assert!((panel.width() - POPOVER_WIDTH).abs() < 30., "{panel:?}");
        let rows = &a.corner.properties.rows;
        let strip = rows[&format!("tab {}", Tab::Active.label())];
        let form: Vec<(&String, Rect)> = rows
            .iter()
            .filter(|(k, _)| !k.starts_with("tab ") && !k.contains('/') && !k.ends_with('⏷'))
            // A tall tab can scroll. Check the part of each row visible in the panel.
            .map(|(key, rect)| (key, rect.intersect(panel)))
            .filter(|(_, rect)| rect.is_positive())
            .collect();
        assert!(!form.is_empty(), "{tab:?}");
        for (i, (name, rect)) in form.iter().enumerate() {
            assert!(
                rect.right() <= strip.left() + 0.5,
                "{name} clear of the tabs"
            );
            for (other, r) in &form[i + 1..] {
                assert!(rect.intersect(*r).area() < 1., "{name} overlaps {other}");
            }
        }
        let tabs: Vec<Rect> = Tab::ALL
            .iter()
            .map(|t| rows[&format!("tab {}", t.label())])
            .collect();
        for pair in tabs.windows(2) {
            assert!(pair[1].top() >= pair[0].bottom() - 0.5);
        }
    }
}

#[test]
fn folded_sections_and_the_last_tab_are_remembered() {
    let (mut a, ctx) = two_views();
    a.toggle_view_properties(0, None);
    a.corner.properties.tab = Tab::Visibility;
    settle(&mut a, &ctx);
    let key = "Visibility/Item Visibility";
    let bar = a.corner.properties.rows[key];
    click(&mut a, &ctx, bar.center());
    assert!(a.corner.properties.collapsed.contains(key));
    assert!(
        !a.corner.properties.rows.contains_key(key::LIGHTS),
        "folded"
    );
    a.close_view_properties();
    settle(&mut a, &ctx);
    let mut b = box_app();
    b.environment = a.environment.clone();
    b.load_view_properties();
    assert!(b.corner.properties.collapsed.contains(key));
    assert_eq!(b.corner.properties.tab, Tab::Visibility);
}

#[test]
fn split_copies_the_views_panel_settings() {
    let mut a = box_app();
    let ctx = Context::default();
    settle(&mut a, &ctx);
    a.display.settings.inactive.style = Style::Wireframe;
    a.display.settings.inactive.wire_color = Some([200, 0, 0]);
    a.display.settings.drawing.inactive_invisible = true;
    a.split_view();
    settle(&mut a, &ctx);
    assert_eq!(a.displays[&1].settings, a.displays[&0].settings);
    assert_eq!(
        a.displays[&1].settings.inactive.wire_color,
        Some([200, 0, 0])
    );
}

#[test]
fn the_overlay_actions_set_the_active_meshes_overlay() {
    let mut a = box_app();
    for (name, overlay) in [
        ("wireframe overlay none", Overlay::None),
        ("wireframe overlay colored", Overlay::Colored),
        ("wireframe overlay uniform", Overlay::Uniform),
    ] {
        a.execute(name);
        assert_eq!(a.display.settings.active.overlay, overlay);
    }
    // The inactive group keeps its own (VS-6 default: Colored).
    assert_eq!(a.display.settings.inactive.overlay, Overlay::Colored);
}

#[test]
fn a_saved_default_starts_new_views() {
    let mut a = box_app();
    let mut settings = view_display::Settings::default();
    settings.drawing.background = view_display::Background::Gradient;
    a.corner.properties.presets.default = Some(settings);
    assert_eq!(
        a.new_view_display().settings.drawing.background,
        view_display::Background::Gradient
    );
}

#[test]
fn settings_saved_before_the_new_rows_load_with_their_defaults() {
    let old = r#"{"grid":true,"item_mode_wireframe":false,"show_verts":false,
        "show_vertices":"Never","uv_seams":false,"smoothing":true,
        "inactive_same_as_active":false,"inactive_invisible":false}"#;
    let d: view_display::Drawing = serde_json::from_str(old).unwrap();
    assert!(d.controls && d.meshes && d.rollovers);
    assert_eq!(d.background, view_display::Background::None);
    // A whole layout's settings from before the wire colours.
    let view = r#"{"0":{"drawing":{"grid":true,"item_mode_wireframe":false,"show_verts":false,
        "show_vertices":"Never","uv_seams":false,"smoothing":true,
        "inactive_same_as_active":false,"inactive_invisible":false},
        "active":{"style":"Shaded","overlay":"Uniform","opacity":100,"smoothing":true},
        "inactive":{"style":"Default","overlay":"None","opacity":100,"smoothing":true}}}"#;
    let s: BTreeMap<u32, view_display::Settings> = serde_json::from_str(view).unwrap();
    assert_eq!(s[&0].active.opacity, 100, "saved values kept");
    assert_eq!(s[&0].inactive.wire_color, None);
}

#[test]
fn visibility_rows_edit_the_views_settings() {
    // Spec v2.1 section 8 (P2).
    let mut s = view_display::Settings::default();
    let d = s.drawing;
    assert!(d.locators && d.faded_grid && d.grid_axes && d.selections);
    assert!(d.selected_filling && d.selected_outline && d.rollovers);
    assert!(!d.texture_locators && !d.scene_lighting && !d.selection_normals);
    for k in [
        key::LOCATORS,
        key::TEXTURE_LOCATORS,
        key::SCENE_LIGHTING,
        key::FADED_GRID,
        key::GRID_AXES,
        key::GROUND_AXES,
        key::PLANE_BADGE,
        key::SELECTIONS,
        key::SELECTION_NORMALS,
        key::SELECTED_FILLING,
        key::SELECTED_OUTLINE,
    ] {
        let before = s;
        let on = {
            let tabs = panel_tabs(false, &[]);
            panel_values(&all_rows(&tabs), &s, Some(View::Top), false).bool(k)
        };
        edit(&mut s, k, Value::Bool(!on));
        assert_ne!(s, before, "{k} changed the settings");
        let tabs = panel_tabs(false, &[]);
        let values = panel_values(&all_rows(&tabs), &s, Some(View::Top), false);
        assert_eq!(values.bool(k), !on, "{k} reads back");
    }
}

/// Jason, 2026-12-25: off shows the ground grid alone, on adds the work
/// plane's grid, and the ground grid only hides when Show Grid says so.
#[test]
fn show_grid_and_show_work_plane_are_separate_by_default() {
    let mut s = view_display::Settings::default();
    let d = s.drawing;
    assert!(!d.work_plane_grid(false) && d.work_plane_grid(true));
    assert!(d.floor_grid(false, false) && d.floor_grid(true, true));
    let tabs = panel_tabs(false, &[]);
    let label = |s: &view_display::Settings, k: &str| {
        let values = panel_values(&all_rows(&tabs), s, Some(View::Top), false);
        let choices = if k == key::GRID {
            names(&SHOW_GRID)
        } else {
            names(&SHOW_WORK_PLANE)
        };
        choices[values.choice(k)].to_owned()
    };
    assert_eq!(label(&s, key::GRID), "Always");
    assert_eq!(label(&s, key::WORK_PLANE), "Active");
    // Inactive Work Plane: the drawn work plane replaces the ground grid.
    edit(&mut s, key::GRID, Value::Choice(1));
    assert_eq!(label(&s, key::GRID), "Inactive Work Plane");
    assert!(s.drawing.floor_grid(false, true) && !s.drawing.floor_grid(true, true));
    assert!(s.drawing.floor_grid(true, false), "no plane drawn: kept");
    // Always: the automatic plane too.
    edit(&mut s, key::WORK_PLANE, Value::Choice(0));
    assert!(s.drawing.work_plane_grid(false));
    // Never / Never: none.
    edit(&mut s, key::GRID, Value::Choice(2));
    edit(&mut s, key::WORK_PLANE, Value::Choice(2));
    assert!(!s.drawing.floor_grid(false, false) && !s.drawing.work_plane_grid(true));
    assert_eq!(label(&s, key::GRID), "Never");
    // Back on from the Display menu: always.
    s.drawing.grid = true;
    assert_eq!(label(&s, key::GRID), "Always");
}

/// Views saved with the old defaults load with the new ones; the same
/// choices picked from now on are kept.
#[test]
fn saved_views_leave_the_old_grid_defaults_behind() {
    use view_display::{Drawing, WorkPlaneShow};
    let mut old = serde_json::to_value(Drawing::default()).unwrap();
    old["grid_follows_work_plane"] = true.into();
    old["work_plane"] = "Always".into();
    let loaded: Drawing = serde_json::from_value(old).unwrap();
    assert_eq!(loaded, Drawing::default());
    for work_plane in [
        WorkPlaneShow::Always,
        WorkPlaneShow::Active,
        WorkPlaneShow::Never,
    ] {
        for grid_follows_work_plane in [false, true] {
            let picked = Drawing {
                work_plane,
                grid_follows_work_plane,
                ..Default::default()
            };
            let text = serde_json::to_string(&picked).unwrap();
            assert_eq!(serde_json::from_str::<Drawing>(&text).unwrap(), picked);
        }
    }
}

#[test]
fn show_selections_off_greys_the_four_rows_under_it() {
    // VP-T10.
    let mut s = view_display::Settings::default();
    let under = [
        key::SELECTION_NORMALS,
        key::SELECTED_FILLING,
        key::SELECTED_OUTLINE,
        key::ROLLOVERS,
    ];
    assert!(under.iter().all(|k| enabled(&s, k)));
    edit(&mut s, key::SELECTIONS, Value::Bool(false));
    assert!(under.iter().all(|k| !enabled(&s, k)));
    assert!(!s.drawing.shows_rollovers(), "no pre-highlight either");
}

#[test]
fn faded_grid_reaches_the_grid_shader() {
    let a = box_app();
    let r = Rect::from_min_size(Pos2::ZERO, vec2(400., 300.));
    let make = |fade| {
        crate::grid::PlaneGrid::new(
            &a.camera,
            r,
            crate::grid::Display {
                plane: 0,
                turn: None,
                center: DVec3::ZERO,
                axes: crate::grid::Axes::Hidden,
                workplane: false,
                visible: true,
                opacity: 1.,
                zero_axes: false,
                fade,
            },
            1.,
        )
        .data
    };
    assert_eq!(make(true)[41], 1.);
    assert_eq!(make(false)[41], 0.);
}

#[test]
fn advanced_ambient_reaches_the_look() {
    // P5: Advanced Options > Ambient Intensity and Ambient Color.
    let mut d = view_display::ViewDisplay::default();
    let [look, _] = crate::gpu::Look::pair(&d, operandi_core::Mode::Polygon);
    assert_eq!(look.ambient, [0.44; 3], "44 % white by default (VS-3)");
    edit(&mut d.settings, key::AMBIENT_INTENSITY, Value::Number(100.));
    edit(
        &mut d.settings,
        key::AMBIENT_COLOR,
        Value::Colour([1., 0., 0.]),
    );
    assert_eq!(d.settings.drawing.ambient_intensity, 100);
    assert_eq!(d.settings.drawing.ambient_color, [255, 0, 0]);
    let [look, inactive] = crate::gpu::Look::pair(&d, operandi_core::Mode::Polygon);
    assert_eq!(look.ambient, [1., 0., 0.]);
    assert_eq!(inactive.ambient, [1., 0., 0.], "the whole view");
}

#[test]
fn independent_point_size_sets_this_views_dots() {
    let mut a = box_app();
    let prefs = [
        a.selection_preferences.point_radius(),
        a.selection_preferences.selected_point_radius(),
    ];
    assert_eq!(a.point_radii(), prefs);
    assert!(!enabled(&a.display.settings, key::POINT_SIZE), "greyed");
    edit(
        &mut a.display.settings,
        key::INDEPENDENT_POINT_SIZE,
        Value::Bool(true),
    );
    assert!(enabled(&a.display.settings, key::POINT_SIZE));
    edit(&mut a.display.settings, key::POINT_SIZE, Value::Number(12.));
    let [r, selected] = a.point_radii();
    assert_eq!(r, 12. * 2.5 / 3.);
    assert_eq!(selected, r * a.selection_preferences.selected_point_scale);
}

#[test]
fn transparency_overrides_rows_and_greying() {
    // VP-80.
    let mut s = view_display::Settings::default();
    assert!(!s.active.transparency.on());
    assert!(enabled(&s, "active.t_mode"));
    for k in [
        "active.t_front_color",
        "active.t_back_opacity",
        "active.t_overlay",
    ] {
        assert!(!enabled(&s, k), "{k} greyed while Normal");
    }
    edit(&mut s, "active.t_mode", Value::Choice(1));
    assert_eq!(s.active.transparency.mode, TransparencyMode::Ghost);
    for k in [
        "active.t_front_color",
        "active.t_front_opacity",
        "active.t_back_color",
        "active.t_flat",
    ] {
        assert!(enabled(&s, k), "{k}");
    }
    // X-Ray: the front polygons are clear, so their rows grey.
    edit(&mut s, "active.t_mode", Value::Choice(2));
    assert!(!enabled(&s, "active.t_front_opacity"));
    assert!(enabled(&s, "active.t_back_opacity"));
    edit(&mut s, "active.t_back_opacity", Value::Number(40.));
    edit(&mut s, "active.t_overlay", Value::Bool(true));
    assert_eq!(s.active.transparency.back_opacity, 40);
    assert!(s.active.transparency.overlay);
    assert!(!s.inactive.transparency.on(), "the inactive group's own");
    // Not with the Wireframe style.
    edit(
        &mut s,
        "active.style",
        Value::Choice(style_index(Style::Wireframe)),
    );
    assert!(!enabled(&s, "active.t_mode"));
    let d = view_display::ViewDisplay {
        settings: s,
        ..Default::default()
    };
    let [look, _] = crate::gpu::Look::pair(&d, operandi_core::Mode::Polygon);
    assert!(!look.see_through());
    // Overlay is on the Active Meshes tab only.
    let tabs = panel_tabs(false, &[]);
    assert!(
        all_rows(&tabs)
            .iter()
            .all(|r| r.key != "inactive.t_overlay")
    );
}

#[test]
fn a_see_through_look_carries_its_rows() {
    let mut d = view_display::ViewDisplay::default();
    d.settings.active.transparency.mode = TransparencyMode::Ghost;
    d.settings.active.transparency.flat = true;
    let [look, inactive] = crate::gpu::Look::pair(&d, operandi_core::Mode::Polygon);
    assert!(look.see_through() && !inactive.see_through());
    let rows = crate::gpu::transparency_rows(&look.transparency);
    assert_eq!(rows[0][3], 0.25, "front opacity");
    assert_eq!(rows[1][3], 0.6, "back opacity");
    assert_eq!(rows[2], [1., 1., 0., 0.], "Ghost, flat, no overlay");
    // Saved settings without the field load as Normal, and Normal isn't
    // written.
    let text = serde_json::to_string(&view_display::Group::default()).unwrap();
    assert!(!text.contains("transparency"));
}

#[test]
fn backdrop_overlay_sits_beside_show_backdrop_and_greys_with_it() {
    // BD-76/77: a view option next to Show Backdrop, off by default,
    // greyed (UIC-92) while Show Backdrop is off.
    let tabs = panel_tabs(false, &[]);
    let rows = all_rows(&tabs);
    let at = |k: &str| rows.iter().position(|r| r.key == k).unwrap();
    assert_eq!(at(key::BACKDROP_OVERLAY), at(key::BACKDROPS) + 1);
    let mut s = view_display::Settings::default();
    assert!(!s.drawing.backdrop_overlay);
    assert!(enabled(&s, key::BACKDROP_OVERLAY));
    edit(&mut s, key::BACKDROP_OVERLAY, Value::Bool(true));
    assert!(s.drawing.backdrop_overlay);
    edit(&mut s, key::BACKDROPS, Value::Bool(false));
    assert!(!enabled(&s, key::BACKDROP_OVERLAY));
    assert!(
        s.drawing.backdrop_overlay,
        "kept for when Show Backdrop is back"
    );
}

/// Clicking the menu's Quality row from Performance really switches, and the
/// Performance row goes back (Jason 2026-12-22: the menu had only Lux).
#[test]
fn the_display_menu_switches_between_performance_and_quality() {
    // The topmost text reading `label`: the shading rows sit above the
    // viewport presets, which repeat the names.
    fn row(a: &mut Operandi, ctx: &Context, label: &str) -> Pos2 {
        let output = draw(a, ctx, SIZE, vec![]);
        output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == label => {
                    Some(text.visual_bounding_rect().center())
                }
                _ => None,
            })
            .min_by(|a, b| a.y.total_cmp(&b.y))
            .unwrap_or_else(|| panic!("Missing {label:?}"))
    }
    let mut a = box_app();
    let ctx = Context::default();
    settle(&mut a, &ctx);
    a.display = a.new_view_display();
    a.execute("Viewport Preset Performance");
    for (from, to) in [("Performance", "Quality"), ("Quality", "Performance")] {
        assert_eq!(a.shading_button_label(), from);
        let button = row(&mut a, &ctx, from);
        click(&mut a, &ctx, button);
        row(&mut a, &ctx, &format!("✔ {from}"));
        let choice = row(&mut a, &ctx, &format!("    {to}"));
        click(&mut a, &ctx, choice);
        settle(&mut a, &ctx);
        assert_eq!(a.shading_button_label(), to);
    }
}
