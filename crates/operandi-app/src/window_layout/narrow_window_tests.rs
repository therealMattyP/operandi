//! #445: a narrow window keeps every control usable. The mode bar moves
//! the parts that don't fit into its "»" menu, and Item Transform's rows
//! stack a label the column would cut off above its field (UIC-319)
//! instead of squeezing the field past the panel's edge.
use crate::tests::{box_app, draw, pointer};
use crate::window_layout::mode_bar_overflow::ModeBarPart;
use crate::*;

// Jason, 2026-12-17: the mode bar now starts with the tool sets and ends
// with the zone toggles, so a 1440-wide window sends Render and the
// timeline button into "»". With the larger labels (#1810) and the gap
// that keeps the centred buttons clear of the tool sets (2026-12-21),
// 2000 fits the whole bar.
const WIDE: Vec2 = vec2(2000., 900.);
const NARROW: Vec2 = vec2(532., 700.);

fn settle(a: &mut Operandi, ctx: &Context, size: Vec2) {
    // Part widths are measured as they draw and used the next frame.
    for _ in 0..3 {
        draw(a, ctx, size, vec![]);
    }
}

fn item_app() -> (Operandi, Context) {
    let mut a = box_app();
    a.run(Command::Mode(Mode::Item));
    let ctx = Context::default();
    theme::install(&ctx);
    (a, ctx)
}

#[test]
fn the_mode_bar_fits_a_wide_window_without_its_menu() {
    let (mut a, ctx) = item_app();
    settle(&mut a, &ctx, WIDE);
    assert!(
        a.layouts.mode_bar_hidden.is_empty(),
        "{:?}",
        a.layouts.mode_bar_hidden
    );
    assert!(a.layouts.mode_bar_overflow_rect.is_none());
}

#[test]
fn a_narrow_window_moves_the_mode_bars_last_parts_into_its_menu() {
    let (mut a, ctx) = item_app();
    settle(&mut a, &ctx, NARROW);
    let hidden = a.layouts.mode_bar_hidden.clone();
    assert!(!hidden.is_empty(), "nothing moved into the menu");
    // The parts leave from the end, in order. The timeline clock is
    // pinned to the window's right edge with the zone toggles
    // (2026-12-21), so it never goes into the menu.
    let mut all = ModeBarPart::ALL.to_vec();
    // Nothing is in the kits' slot here.
    all.retain(|p| ![ModeBarPart::Kits, ModeBarPart::Timeline].contains(p));
    assert!(!hidden.contains(&ModeBarPart::Timeline));
    assert_eq!(hidden, all[all.len() - hidden.len()..].to_vec());
    let button = a.layouts.mode_bar_overflow_rect.expect("the » button");
    let row = a.layouts.mode_bar_rect.unwrap();
    assert!(button.right() <= NARROW.x + 0.5, "» off screen: {button:?}");
    assert!(
        row.right() <= NARROW.x + 0.5,
        "bar clipped: {row:?} hidden {hidden:?} button {button:?}"
    );
    // The button opens the menu with the hidden parts.
    let at = button.center();
    draw(&mut a, &ctx, NARROW, vec![Event::PointerMoved(at)]);
    draw(
        &mut a,
        &ctx,
        NARROW,
        vec![pointer(at, true, Modifiers::NONE)],
    );
    draw(
        &mut a,
        &ctx,
        NARROW,
        vec![pointer(at, false, Modifiers::NONE)],
    );
    draw(&mut a, &ctx, NARROW, vec![]);
    assert!(egui::Popup::is_any_open(&ctx), "the » menu didn't open");
    // UIC-323: one column. Render and Preview share a part; in the menu
    // each has its own line, so the part is two buttons tall and no part
    // sits beside another.
    let parts = a.layouts.mode_bar_menu_parts.clone();
    assert_eq!(
        parts.iter().map(|(part, _)| *part).collect::<Vec<_>>(),
        hidden
    );
    let line = ctx.style().spacing.interact_size.y;
    let (_, render) = parts
        .iter()
        .find(|(part, _)| *part == ModeBarPart::Render)
        .expect("Render is in the menu");
    assert!(
        render.height() >= 2. * line,
        "Render and Preview side by side: {render:?}"
    );
    for pair in parts.windows(2) {
        assert!(
            pair[1].1.top() >= pair[0].1.bottom() - 0.5,
            "{:?} beside {:?}",
            pair[1],
            pair[0]
        );
    }
    // Wide again, every part is back in the bar.
    settle(&mut a, &ctx, WIDE);
    assert!(
        a.layouts.mode_bar_hidden.is_empty(),
        "{:?}",
        a.layouts.mode_bar_hidden
    );
}

/// The width of the Properties panel in the report (142 px).
const PANEL: f32 = 142.;

/// Item Transform's rows in a Properties panel `PANEL` wide.
fn narrow_properties(a: &mut Operandi, ctx: &Context) {
    for _ in 0..3 {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(PANEL, 700.))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::form::rows::scope(ui, "narrow-item-transform", |ui| {
                    a.item_mini_properties(ui);
                });
            });
        });
    }
}

#[test]
fn item_transform_fields_stay_inside_a_narrow_panel_and_apart() {
    let (mut a, ctx) = item_app();
    narrow_properties(&mut a, &ctx);
    let rows: Vec<String> = ["translation", "rotation", "scale"]
        .iter()
        .flat_map(|p| (0..3).map(move |k| format!("item-{p}{k}")))
        .collect();
    let mut fields = Vec::new();
    for key in &rows {
        let field = *a.field_rects.get(key).unwrap_or_else(|| panic!("no {key}"));
        let arrows = a.field_rects[&format!("{key}-arrows")];
        assert!(
            arrows.right() <= PANEL + 0.5,
            "{key} arrows past the edge: {arrows:?}"
        );
        assert!(field.width() >= 30., "{key} squeezed: {field:?}");
        assert!(
            field.right() <= PANEL + 0.5,
            "{key} past the edge: {field:?}"
        );
        assert!(
            !arrows.shrink(0.5).intersects(field.shrink(0.5)),
            "{key} arrows over the field"
        );
        fields.push((key, field));
    }
    for (i, (a_key, a_rect)) in fields.iter().enumerate() {
        for (b_key, b_rect) in &fields[i + 1..] {
            assert!(
                !a_rect.shrink(0.5).intersects(b_rect.shrink(0.5)),
                "{a_key} {a_rect:?} overlaps {b_key} {b_rect:?}"
            );
        }
    }
}

#[test]
fn a_label_too_long_for_a_narrow_panel_goes_above_its_field() {
    let (mut a, ctx) = item_app();
    narrow_properties(&mut a, &ctx);
    // UIC-319: "Scale Factor X" doesn't fit 45% of the panel, so the name
    // goes on its own line; #611 (UIC-114): "X" stays beside its field, so
    // the X field lines up with Y's instead of spanning the row.
    let x = a.field_rects["item-scale0"];
    let y = a.field_rects["item-scale1"];
    let x_arrows = a.field_rects["item-scale0-arrows"];
    let y_arrows = a.field_rects["item-scale1-arrows"];
    assert!((x.left() - y.left()).abs() < 0.5, "X {x:?} Y {y:?}");
    assert!(
        (x_arrows.right() - y_arrows.right()).abs() < 0.5,
        "{x_arrows:?} {y_arrows:?}"
    );
    // The name's line sits between the Rotation rows and the X field.
    let above = a.field_rects["item-rotation2"];
    assert!(
        x.top() - above.bottom() >= crate::form::layout::panel::LABEL_LINE,
        "no name line: {above:?} {x:?}"
    );
}

/// #611: the Rotate tool's "Rotation (degrees) X" row, in a panel too
/// narrow for it, keeps "X" beside a field lined up with Y's and Z's, with
/// the name on the line above (UIC-114, UIC-319).
#[test]
fn a_long_vector_label_keeps_its_axis_letter_beside_its_field() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut labels = Vec::new();
    for _ in 0..3 {
        crate::ui_inventory::take_rects();
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(PANEL, 300.))),
            ..Default::default()
        };
        let _ = ctx.run(raw, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                crate::form::rows::scope(ui, "narrow-rotate", |ui| {
                    for label in ["Rotation (degrees) X", "Y", "Z"] {
                        let r = crate::form::rows::row(ui, label, |ui| ui.label("0°"));
                        labels.push(r.response.rect);
                    }
                });
            });
        });
    }
    let rects = crate::ui_inventory::take_rects();
    let (x, y, z) = (rects["Rotation (degrees) X"], rects["Y"], rects["Z"]);
    assert!((x.left() - y.left()).abs() < 0.5, "X {x:?} Y {y:?}");
    assert!((y.left() - z.left()).abs() < 0.5, "Y {y:?} Z {z:?}");
    // The X row's label (the last frame's first label) is the letter, as
    // wide as the label column, not the whole name above the field.
    let x_label = labels[labels.len() - 3];
    let y_label = labels[labels.len() - 2];
    assert!(
        (x_label.width() - y_label.width()).abs() < 0.5,
        "{x_label:?} {y_label:?}"
    );
    assert!(
        x_label.top() >= x.top() - 0.5,
        "X label {x_label:?} not beside {x:?}"
    );
}

/// Every panel's place in the main window's tree.
fn panel_places(a: &Operandi) -> Vec<(operandi_layout::Pane, Rect)> {
    let tiles = &a.views.main.tiles;
    let mut out: Vec<_> = tiles
        .iter()
        .filter_map(|(id, tile)| match tile {
            egui_tiles::Tile::Pane(pane) => tiles.rect(*id).map(|rect| (*pane, rect)),
            _ => None,
        })
        .collect();
    out.sort_by_key(|(pane, _)| *pane);
    out
}

/// #445: while a window edge is dragged, every frame is drawn for a new
/// window size. Each must be laid out for that size at once: a panel
/// that takes a frame or two to find its place (because its size was
/// worked out from where it sat last frame) shows as jitter.
#[test]
fn the_first_frame_at_a_new_window_size_is_already_laid_out_for_it() {
    use crate::layouts_tests::{data_root, launch};
    use crate::toolbar_mode::ToolbarMode;
    let root = data_root();
    for mode in [ToolbarMode::Open, ToolbarMode::Compact] {
        let ctx = Context::default();
        let mut a = launch(&root, &ctx);
        assert!(a.layouts.mixed_dock);
        a.set_toolbar_mode(mode);
        first_frames_are_settled(&mut a, &ctx, mode);
    }
}

fn first_frames_are_settled(
    a: &mut Operandi,
    ctx: &Context,
    mode: crate::toolbar_mode::ToolbarMode,
) {
    settle(a, ctx, WIDE);
    // Shrinking, growing, and a jump after a reversal, as in the report.
    let sizes = [
        vec2(1380., 900.),
        vec2(1300., 860.),
        vec2(1100., 700.),
        vec2(1180., 760.),
        vec2(1440., 900.),
        vec2(900., 600.),
        vec2(700., 520.),
        vec2(1000., 800.),
    ];
    for size in sizes {
        draw(a, ctx, size, vec![]);
        let first = panel_places(a);
        settle(a, ctx, size);
        let settled = panel_places(a);
        for ((pane, now), (_, then)) in first.iter().zip(&settled) {
            let off = (now.min - then.min).abs().max((now.max - then.max).abs());
            assert!(
                off.x <= 0.5 && off.y <= 0.5,
                "{mode:?} {size:?}: {pane:?} drew at {now:?} first, then settled at {then:?}"
            );
        }
        assert_eq!(first.len(), settled.len(), "{size:?}");
    }
}
