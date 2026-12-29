//! The Symmetry and Work Plane option panels, pinnable popovers (Jason,
//! 2026-12-25).
use crate::tests::draw;
use crate::window_layout::option_popovers::OptionPopover::{self, Symmetry, WorkPlane};
use crate::*;

const SIZE: egui::Vec2 = egui::vec2(1600., 1000.);
const AT: Pos2 = pos2(500., 60.);
const OUTSIDE: Pos2 = pos2(1200., 700.);
/// The header strip's height (`popover_header`).
const STRIP: f32 = 16.;

/// Open `which` at `at`, already pinned.
pub(crate) fn open_pinned(a: &mut Operandi, which: OptionPopover, at: Pos2) {
    a.open_option_popover(which, Some(at));
    let state = a.option_popovers.state(which);
    a.option_popovers.set_state(
        which,
        state.map(|s| crate::snapping::PopoverState { pinned: true, ..s }),
    );
}

fn app() -> (Operandi, Context) {
    let mut a = Operandi::empty();
    let ctx = Context::default();
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// Every text drawn and not clipped away, with its place.
fn texts(out: &egui::FullOutput) -> Vec<(String, Pos2)> {
    fn walk(shape: &egui::Shape, into: &mut Vec<(String, Pos2)>) {
        match shape {
            egui::Shape::Text(t) => into.push((t.galley.text().to_owned(), t.pos)),
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, into)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    for s in &out.shapes {
        let from = found.len();
        walk(&s.shape, &mut found);
        let seen = found.split_off(from);
        found.extend(seen.into_iter().filter(|(_, at)| s.clip_rect.contains(*at)));
    }
    found
}

fn press(at: Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    }
}

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![egui::Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![press(at, true)]);
    draw(a, ctx, SIZE, vec![press(at, false)]);
}

fn area(ctx: &Context, which: OptionPopover) -> Rect {
    ctx.memory(|m| m.area_rect(egui::Id::new(which.id())))
        .unwrap()
}

/// Every row is in view, clear of the pin strip, and `last` is the last.
#[test]
fn every_row_is_in_view() {
    for (which, first, middle, last) in [
        (
            WorkPlane,
            "Reset Work Plane",
            ["Edit Work Plane…", "Use Bookmark"],
            "Work Plane Opacity",
        ),
        (
            Symmetry,
            "Axis",
            ["Show Asymmetries", "Toggle Symmetry"],
            "Symmetry Tool",
        ),
    ] {
        let (mut a, ctx) = app();
        a.open_option_popover(which, Some(AT));
        draw(&mut a, &ctx, SIZE, vec![]);
        let out = draw(&mut a, &ctx, SIZE, vec![]);
        let rect = area(&ctx, which);
        let texts = texts(&out);
        let y = |label: &str| {
            texts
                .iter()
                .find(|(t, at)| t == label && rect.contains(*at))
                .unwrap_or_else(|| panic!("{label} is in the {which:?} popover"))
                .1
                .y
        };
        assert!(y(first) > rect.top() + STRIP, "clear of the strip");
        for label in middle {
            assert!(y(first) < y(label) && y(label) < y(last), "{label}");
        }
        assert!(rect.bottom() < SIZE.y, "all of it fits");
    }
}

/// GS-20/21: the reference's rows in its order, then Work Plane Opacity.
/// The app-wide Show Work Plane is gone (GS-10).
#[test]
fn work_plane_rows_follow_the_reference_order() {
    let (mut a, ctx) = app();
    a.open_option_popover(WorkPlane, Some(AT));
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let rect = area(&ctx, WorkPlane);
    let texts = texts(&out);
    let rows = [
        "Reset Work Plane",
        "Align Work Plane to Selection",
        "Rotate Work Plane…",
        "Offset Work Plane…",
        "Edit Work Plane…",
        "Work Plane Tool",
        "Align to Screen",
        "Draw Axes",
        "Assign Bookmark…",
        "Use Bookmark",
        "Grid and Work Plane Settings",
        "Work Plane Opacity",
    ];
    let mut last = rect.top();
    for row in rows {
        let y = texts
            .iter()
            .find(|(t, at)| t == row && rect.contains(*at))
            .unwrap_or_else(|| panic!("{row} is in the popover"))
            .1
            .y;
        assert!(y > last, "{row} comes next");
        last = y;
    }
    // Jason, 2026-12-26: a short list. The rest is in Viewport Properties
    // and Preferences.
    let moved = [
        "Show Work Plane",
        "Fixed",
        "Plane",
        "Ground Grid",
        "Ground X/Z Axes",
        "Actual Plane Badge",
    ];
    let gone = |t: &String| moved.contains(&t.as_str());
    assert!(!texts.iter().any(|(t, at)| gone(t) && rect.contains(*at)));
}

/// GS-22/23/24: the button opens Input > Grid and Work Plane, which holds
/// two groups and no Viewport Fit Factor; that one is on Display.
#[test]
fn the_grid_settings_button_opens_the_preferences_page() {
    use crate::preferences::Page;
    let (mut a, ctx) = app();
    a.preferences_ui.page = Page::Colors;
    open_pinned(&mut a, WorkPlane, AT);
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let button = texts(&out)
        .into_iter()
        .find(|(t, _)| t == "Grid and Work Plane Settings")
        .unwrap()
        .1;
    click(&mut a, &ctx, button + vec2(4., 4.));
    assert!(a.show_preferences);
    assert_eq!(a.preferences_ui.page, Page::Grid);

    a.option_popovers.set_state(WorkPlane, None);
    let page = |a: &mut Operandi| {
        draw(a, &ctx, SIZE, vec![]);
        let out = draw(a, &ctx, SIZE, vec![]);
        texts(&out).into_iter().map(|(t, _)| t).collect::<Vec<_>>()
    };
    let grid = page(&mut a);
    let at = |row: &str| grid.iter().position(|t| t == row).expect(row);
    assert!(at("Work Plane and Grid") < at("Grid Type"));
    assert!(at("Size") < at("Alignment"));
    assert!(at("Alignment") < at("Preferred Plane"));
    assert!(!grid.iter().any(|t| t == "Viewport Fit Factor"));

    // GS-13: Preferred Plane's list opens only with a bias or the lock.
    for (bias, lock, opens) in [(0, false, false), (0, true, true), (50, false, true)] {
        a.units_preferences.lock_preferred = lock;
        a.units_preferences.preferred_bias = bias;
        draw(&mut a, &ctx, SIZE, vec![]);
        let out = draw(&mut a, &ctx, SIZE, vec![]);
        let shown = crate::units_preferences::PLANES[0].1;
        let field = texts(&out).into_iter().find(|(t, _)| t == shown);
        click(&mut a, &ctx, field.unwrap().1 + vec2(4., 4.));
        let listed = page(&mut a);
        let open = listed.iter().filter(|t| *t == shown).count() > 1;
        assert_eq!(open, opens, "bias {bias}, lock {lock}");
        // Close the list again.
        click(&mut a, &ctx, OUTSIDE);
    }
    a.preferences_ui.page = Page::Display;
    assert!(page(&mut a).iter().any(|t| t == "Viewport Fit Factor"));
}

/// UIC-62/64: a click outside closes it, unless its circle pinned it; the
/// circle then closes it.
#[test]
fn a_click_outside_closes_it_unless_pinned() {
    for which in OptionPopover::ALL {
        let (mut a, ctx) = app();
        a.open_option_popover(which, Some(AT));
        draw(&mut a, &ctx, SIZE, vec![]);
        assert!(a.option_popovers.state(which).is_some());
        click(&mut a, &ctx, OUTSIDE);
        assert!(a.option_popovers.state(which).is_none(), "closed");

        a.open_option_popover(which, Some(AT));
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![]);
        let rect = area(&ctx, which);
        // The circle: the strip's right end, inside the frame's margin.
        let margin = f32::from(ctx.style().spacing.menu_margin.right);
        let circle = pos2(rect.right() - margin - 9., rect.top() + margin + 9.);
        click(&mut a, &ctx, circle);
        assert!(a.option_popovers.state(which).unwrap().pinned, "pinned");
        click(&mut a, &ctx, OUTSIDE);
        assert!(a.option_popovers.state(which).is_some(), "stays open");
        click(&mut a, &ctx, circle);
        assert!(a.option_popovers.state(which).is_none(), "closes it");
    }
}

/// UIC-181: one unpinned popover at a time, whichever opens second; a
/// pinned one stays.
#[test]
fn unpinned_popovers_close_each_other() {
    let (mut a, _) = app();
    a.open_snapping_options();
    a.open_option_popover(Symmetry, None);
    assert!(a.snapping_options.is_none());
    a.open_option_popover(WorkPlane, None);
    assert!(a.option_popovers.state(Symmetry).is_none());
    a.open_snapping_options();
    assert!(a.option_popovers.state(WorkPlane).is_none());
    // Pressed again, it closes.
    a.open_option_popover(WorkPlane, None);
    a.open_option_popover(WorkPlane, None);
    assert!(a.option_popovers.state(WorkPlane).is_none());

    open_pinned(&mut a, Symmetry, AT);
    a.open_option_popover(WorkPlane, None);
    assert!(a.option_popovers.state(Symmetry).is_some(), "pinned stays");
}

/// UIC-64: a pinned one comes back in the same place next launch; a
/// closed one doesn't.
#[test]
fn a_pinned_one_comes_back_next_launch() {
    for which in OptionPopover::ALL {
        let (mut a, ctx) = app();
        open_pinned(&mut a, which, AT);
        draw(&mut a, &ctx, SIZE, vec![]);
        let mut b = Operandi::empty();
        b.environment = a.environment.clone();
        b.restore_pinned_popovers();
        for each in OptionPopover::ALL {
            let state = b.option_popovers.state(each);
            let place = state.map(|s| (s.at, s.pinned));
            assert_eq!(place, (each == which).then_some((AT, true)));
        }

        a.option_popovers.set_state(which, None);
        draw(&mut a, &ctx, SIZE, vec![]);
        b.restore_pinned_popovers();
        assert!(b.option_popovers.state(which).is_none());
    }
}

/// A command in the Symmetry panel runs and leaves a pinned panel open.
#[test]
fn symmetry_commands_run_from_the_panel() {
    let (mut a, ctx) = app();
    open_pinned(&mut a, Symmetry, AT);
    draw(&mut a, &ctx, SIZE, vec![]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let toggle = texts(&out)
        .into_iter()
        .find(|(t, _)| t == "Toggle Symmetry")
        .unwrap()
        .1;
    click(&mut a, &ctx, toggle + vec2(4., 4.));
    assert_eq!(a.editor.symmetry.axis, Some(0));
    assert!(a.option_popovers.state(Symmetry).is_some());
}
