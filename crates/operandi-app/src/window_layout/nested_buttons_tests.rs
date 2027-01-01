//! Nested buttons and Option (nested_buttons.rs, UIC-27; Jason,
//! 2026-12-23): the swap while the key is held, and that a click runs what
//! the button showed at the press (MB-10/12).
use crate::tests::{draw, draw_held, pointer};
use crate::*;

const SIZE: Vec2 = vec2(1440., 1400.);
const ARRAY: &str = "flyout:Array";

/// The Duplicate tab with a mesh to copy.
fn duplicate_tab() -> (Operandi, Context) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.activate(Tool::Box);
    a.run(Command::Apply);
    a.run(Command::Drop);
    a.category = toolbox::Category::Duplicate;
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    (a, ctx)
}

/// The texts drawn inside `rect`, joined (a button's label).
fn label_in(out: &FullOutput, rect: Rect) -> String {
    fn find(s: &egui::Shape, rect: Rect, found: &mut Vec<String>) {
        match s {
            egui::Shape::Text(t) if rect.contains(t.visual_bounding_rect().center()) => {
                found.push(t.galley.text().to_owned());
            }
            egui::Shape::Vec(shapes) => shapes.iter().for_each(|s| find(s, rect, found)),
            _ => {}
        }
    }
    let mut found = Vec::new();
    out.shapes
        .iter()
        .for_each(|s| find(&s.shape, rect, &mut found));
    found.join(" ")
}

/// What the stack `key` reads with `mods` held, the pointer elsewhere.
fn reads(a: &mut Operandi, ctx: &Context, key: &str, mods: Modifiers) -> String {
    let out = draw_held(a, ctx, SIZE, vec![], mods);
    label_in(&out, a.form_rects[&format!("flyout:{key}")])
}

/// Presses with `down` held and lets go a frame later with `up` held.
fn click(a: &mut Operandi, ctx: &Context, at: Pos2, down: Modifiers, up: Modifiers) {
    draw_held(a, ctx, SIZE, vec![Event::PointerMoved(at)], down);
    draw_held(a, ctx, SIZE, vec![pointer(at, true, down)], down);
    draw_held(a, ctx, SIZE, vec![pointer(at, false, up)], up);
    draw(a, ctx, SIZE, vec![]);
}

#[test]
fn holding_option_turns_array_into_instance_array_and_back() {
    let (mut a, ctx) = duplicate_tab();
    assert_eq!(reads(&mut a, &ctx, "Array", Modifiers::NONE), "Array");
    let rect = a.form_rects[ARRAY];
    let held = reads(&mut a, &ctx, "Array", Modifiers::ALT);
    assert_eq!(held, "Instance Array");
    assert_eq!(a.form_rects[ARRAY], rect, "nothing moves (OPS-03)");
    assert_eq!(reads(&mut a, &ctx, "Array", Modifiers::NONE), "Array");
}

#[test]
fn a_click_runs_what_the_button_showed_at_the_press() {
    let none = Modifiers::NONE;
    let alt = Modifiers::ALT;
    for (down, up, instances) in [
        (none, none, false),
        (alt, alt, true),
        // Option let go just before the mouse button, and the reverse.
        (alt, none, true),
        (none, alt, false),
    ] {
        let (mut a, ctx) = duplicate_tab();
        let at = a.form_rects[ARRAY].center();
        click(&mut a, &ctx, at, down, up);
        let ran = if instances { "Instance Array" } else { "Array" };
        assert_eq!(a.editor.live_tool_label(), Some(ran), "{down:?} {up:?}");
    }
}

/// OPS-01..02: every stack of the measured list, all at once.
#[test]
fn the_duplicate_tab_swaps_the_measured_list() {
    let (mut a, ctx) = duplicate_tab();
    for (normal, option) in [
        ("Clone", "Instance Clone"),
        ("Curve Clone", "Curve Instance"),
        ("Scatter Clone", "Instance Scatter"),
        ("Array", "Instance Array"),
        ("Radial Array", "Instance Radial Array"),
        ("Mirror", "Instance Mirror"),
    ] {
        // The key hint is the shown button's own (OPS-05): Mirror has one,
        // Instance Mirror has none.
        let bound = a.bindings.get(normal).filter(|keys| !keys.is_empty());
        let hint = bound.map(|keys| input::display_chord(keys));
        let hinted = hint.map_or(normal.into(), |keys| format!("{normal} {keys}"));
        assert_eq!(reads(&mut a, &ctx, normal, Modifiers::NONE), hinted);
        assert_eq!(reads(&mut a, &ctx, normal, Modifiers::ALT), option);
    }
    // This one swaps on Ctrl, not Option.
    let extrude = "Curve Extrude";
    assert_eq!(reads(&mut a, &ctx, extrude, Modifiers::ALT), extrude);
    let ctrl = reads(&mut a, &ctx, extrude, Modifiers::CTRL);
    assert_eq!(ctrl, "Bezier Extrude");
}

/// OPS-14 and MB-Q3: a stack wearing a later entry, and a pair of keys
/// with no variant, leave the button as it is.
#[test]
fn a_picked_entry_and_unmatched_keys_do_not_swap() {
    let (mut a, ctx) = duplicate_tab();
    let both = Modifiers::ALT | Modifiers::SHIFT;
    assert_eq!(reads(&mut a, &ctx, "Array", both), "Array");
    ctx.data_mut(|d| d.insert_temp(Id::new(("form-flyout-face", "Array")), 1usize));
    for mods in [Modifiers::NONE, Modifiers::ALT] {
        assert_eq!(reads(&mut a, &ctx, "Array", mods), "Instance Array");
    }
}

/// OPS-07: a stack whose form names no alternate never swaps.
#[test]
fn a_stack_without_its_own_alternate_does_not_swap() {
    let (mut a, ctx) = duplicate_tab();
    a.category = toolbox::Category::Deform;
    draw(&mut a, &ctx, SIZE, vec![]);
    let face = reads(&mut a, &ctx, "Soft Drag", Modifiers::ALT);
    assert!(face.starts_with("Soft Drag"), "{face}");
}

/// OPS table: the swaps that aren't stacked buttons, on Shift, Ctrl and
/// Option.
#[test]
fn single_buttons_swap_on_their_own_keys() {
    use crate::toolbox::Category;
    for (category, line, mods, want) in [
        (
            Category::Topology,
            "operandi.topology.tool \"Smooth\"",
            Modifiers::CTRL,
            "Smooth Brush",
        ),
        (
            Category::Edge,
            "Edge Subdivide",
            Modifiers::ALT,
            "Options...",
        ),
    ] {
        let (mut a, ctx) = duplicate_tab();
        a.category = category;
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![]);
        let rect = a.form_rects[line];
        let held = draw_held(&mut a, &ctx, SIZE, vec![], mods);
        assert_eq!(label_in(&held, rect), want);
        let free = draw(&mut a, &ctx, SIZE, vec![]);
        assert_ne!(label_in(&free, rect), want);
    }
    // An icon-only button swaps its picture: Text becomes the plane.
    let (mut a, ctx) = duplicate_tab();
    a.category = Category::Create;
    let planes =
        |out: &FullOutput| crate::button_badge::icon_count(&ctx, out, icons::Icon::PrimPlane);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(planes(&draw(&mut a, &ctx, SIZE, vec![])), 0);
    let held = draw_held(&mut a, &ctx, SIZE, vec![], Modifiers::SHIFT);
    assert_eq!(planes(&held), 1);
}

/// The mode bar's Work Plane does the same, without changing width.
#[test]
fn work_plane_reads_options_while_option_is_held() {
    // Wide enough that no part goes into the » menu.
    const WIDE: Vec2 = vec2(2600., 900.);
    let ctx = Context::default();
    let mut a = crate::layouts_tests::launch(&crate::layouts_tests::data_root(), &ctx);
    for _ in 0..3 {
        draw(&mut a, &ctx, WIDE, vec![]);
    }
    let mut look = |mods| {
        let out = draw_held(&mut a, &ctx, WIDE, vec![], mods);
        let rect = a.layouts.mode_bar_rects["part:Work Plane"];
        (label_in(&out, rect), rect)
    };
    let (label, rect) = look(Modifiers::NONE);
    assert!(label.starts_with("Work Plane"), "{label}");
    let (held, held_rect) = look(Modifiers::ALT);
    assert!(held.starts_with("Options"), "{held}");
    assert_eq!(held_rect, rect);
}

/// #2217: Mesh Paint is a stack on the Duplicate tab, so Mesh Paint Instance and
/// Mesh Paint Instancer can be picked with the mouse alone; the picked one
/// starts and the button wears it. The keys still swap it (UIC-27).
#[test]
fn mesh_paint_lists_its_three_kinds() {
    const KINDS: [&str; 3] = ["Mesh Paint", "Mesh Paint Instance", "Mesh Paint Instancer"];
    let right = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Secondary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    {
        let category = toolbox::Category::Duplicate;
        for kind in KINDS {
            let (mut a, ctx) = duplicate_tab();
            a.category = category;
            draw(&mut a, &ctx, SIZE, vec![]);
            draw(&mut a, &ctx, SIZE, vec![]);
            let at = a.form_rects["flyout:Mesh Paint"].center();
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
            draw(&mut a, &ctx, SIZE, vec![right(at, true)]);
            draw(&mut a, &ctx, SIZE, vec![right(at, false)]);
            draw(&mut a, &ctx, SIZE, vec![]);
            let row = a.form_rects[kind].center();
            let none = Modifiers::NONE;
            click(&mut a, &ctx, row, none, none);
            let Some(crate::create_utility::Utility::MeshPaint(s)) = a.utility else {
                panic!("{category:?} {kind}: {}", a.status);
            };
            assert_eq!(s.instances, kind == KINDS[1], "{category:?} {kind}");
            assert_eq!(s.replicas, kind == KINDS[2], "{category:?} {kind}");
        }
    }
    let (mut a, ctx) = duplicate_tab();
    for (mods, want) in [
        (Modifiers::NONE, KINDS[0]),
        (Modifiers::ALT, KINDS[1]),
        (Modifiers::CTRL, KINDS[2]),
    ] {
        assert_eq!(reads(&mut a, &ctx, "Mesh Paint", mods), want);
    }
}
