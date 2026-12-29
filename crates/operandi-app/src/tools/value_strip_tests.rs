//! The value strip in the running window (UIC-332; `value_strip.rs`).
use crate::haul_tests::{SIZE, haul, open_space};
use crate::tests::{draw, key};
use crate::tools::mini_fields_tests::started;
use crate::tools::value_strip::{FADE_SECONDS, HOLD_SECONDS};
use crate::*;

fn focused(ctx: &Context) -> bool {
    ctx.memory(|m| m.focused())
        .is_some_and(|id| crate::numeric_tab::is_text_field(ctx, id))
}

/// Polygon Bevel on the box, its left drag done: Inset and Shift changed.
fn bevel_dragged(ctx: &Context) -> Box<Operandi> {
    theme::install(ctx);
    let mut a = started(|a| a.activate(Tool::Bevel)).unwrap();
    draw(&mut a, ctx, SIZE, vec![]);
    let from = open_space(&a);
    let to = from + vec2(40., -40.);
    haul(
        &mut a,
        ctx,
        PointerButton::Primary,
        from,
        to,
        Modifiers::NONE,
    );
    a
}

fn inset(a: &Operandi) -> f64 {
    a.editor.session.live.as_ref().unwrap().params.inset
}

/// Drag, Tab, type, Enter: the number lands, the tool stays on and the
/// keyboard goes back to the view.
#[test]
fn drag_then_tab_types_the_exact_number() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    assert_eq!(a.value_strip_keys(), ["inset", "shift"]);
    let shift = a.editor.session.live.as_ref().unwrap().params.shift;
    let subdivided = a.editor.scene.active().unwrap().subdivision.clone();
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    assert!(focused(&ctx), "Tab opened the first value");
    assert_eq!(a.editor.scene.active().unwrap().subdivision, subdivided);
    draw(&mut a, &ctx, SIZE, vec![Event::Text("0.125".into())]);
    // Tab accepts and moves on to Shift; Enter there leaves it as it was.
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!((inset(&a) - 0.125).abs() < 1e-9, "{}", inset(&a));
    assert!(focused(&ctx), "Tab went on to the second value");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!focused(&ctx), "Enter gives the keyboard back");
    let live = a.editor.session.live.as_ref().expect("Bevel is still on");
    assert!((live.params.shift - shift).abs() < 1e-3);
}

/// The texts drawn on the strip, top to bottom.
fn strip_texts(out: &FullOutput, strip: Rect) -> Vec<String> {
    fn walk(shape: &Shape, strip: Rect, found: &mut Vec<String>) {
        match shape {
            Shape::Text(t) if strip.contains(t.pos + t.galley.rect.center().to_vec2()) => {
                found.push(t.galley.text().to_owned());
            }
            Shape::Vec(shapes) => shapes.iter().for_each(|s| walk(s, strip, found)),
            _ => {}
        }
    }
    let mut found = vec![];
    for c in &out.shapes {
        walk(&c.shape, strip, &mut found);
    }
    found
}

/// Few digits while it shows, the whole number once open; opening a value
/// and leaving it alone doesn't round it.
#[test]
fn values_read_short_and_open_in_full() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    let live = a.editor.session.live.as_mut().unwrap();
    live.params.inset = 0.12345;
    live.params.shift = 1.23456;
    a.fields.insert("inset".into(), "0.12345 m".into());
    a.fields.insert("shift".into(), "1.23456 m".into());
    a.confirmed_fields.clone_from(&a.fields);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let strip = *a.overlay_rects.last().expect("the strip is drawn");
    let shown = strip_texts(&out, strip);
    assert!(shown.contains(&"123 mm".into()), "{shown:?}");
    assert!(shown.contains(&"1.235 m".into()), "{shown:?}");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    let out = draw(&mut a, &ctx, SIZE, vec![]);
    let shown = strip_texts(&out, strip);
    assert!(shown.contains(&"0.12345 m".into()), "{shown:?}");
    assert!(shown.contains(&"1.235 m".into()), "{shown:?}");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!((inset(&a) - 0.12345).abs() < 1e-9, "{}", inset(&a));
}

/// Angles and percentages read to one decimal, and nothing reads as 0
/// unless it is.
#[test]
fn short_text_keeps_the_unit_and_small_values() {
    use crate::scrub::{Kind, short_text, without_arrows};
    assert_eq!(short_text("1.23456 m", Kind::Distance), None, "only here");
    without_arrows(|| {
        for (text, kind, short) in [
            ("45.27314 °", Kind::Angle, "45.3 °"),
            ("0.0312 °", Kind::Angle, "0.031 °"),
            ("33.33333 %", Kind::Scalar, "33.3 %"),
            ("1.23456", Kind::Scalar, "1.235"),
            ("12", Kind::Count, "12"),
            ("0 m", Kind::Distance, "0 m"),
        ] {
            assert_eq!(short_text(text, kind).as_deref(), Some(short), "{text}");
        }
        assert_eq!(short_text("(mixed)", Kind::Scalar), None);
    });
}

/// OH-13: Enter opens it too, and Esc puts the value back.
#[test]
fn enter_opens_it_and_esc_keeps_the_value() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    let before = inset(&a);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    assert!(focused(&ctx));
    draw(&mut a, &ctx, SIZE, vec![Event::Text("9".into())]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(!focused(&ctx));
    assert_eq!(inset(&a), before);
    assert!(a.editor.session.live.is_some(), "Esc closed only the field");
}

/// It fades a moment after the drag, but not while a value is typed; once
/// gone, Tab has its usual job again.
#[test]
fn it_fades_unless_a_value_is_being_typed() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    a.age_value_strip(HOLD_SECONDS + FADE_SECONDS - 0.1);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.age_value_strip(HOLD_SECONDS + FADE_SECONDS - 0.1);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.value_strip_keys().len(), 2, "typing keeps it up");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    a.age_value_strip(HOLD_SECONDS + FADE_SECONDS + 0.1);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.value_strip_keys().is_empty());
    let mut raw = RawInput {
        events: vec![key(Key::Tab)],
        ..Default::default()
    };
    a.value_strip_take_keys(&ctx, &mut raw);
    assert_eq!(raw.events.len(), 1, "Tab is left alone");
}

/// Held still, it fades with the button down, and the release doesn't
/// bring it back; one undo takes back only the typed number.
#[test]
fn holding_still_lets_it_fade_and_undo_takes_back_the_typing() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    let dragged = inset(&a);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    draw(&mut a, &ctx, SIZE, vec![Event::Text("0.125".into())]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    a.execute("app.undo");
    assert!((inset(&a) - dragged).abs() < 1e-9, "{}", a.status);

    let from = open_space(&a);
    let press = |pressed, pos| crate::tests::pointer(pos, pressed, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(&mut a, &ctx, SIZE, vec![press(true, from)]);
    let to = from + vec2(40., -40.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    assert!(!a.value_strip_keys().is_empty());
    a.age_value_strip(HOLD_SECONDS + FADE_SECONDS);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.value_strip_keys().is_empty(), "faded while held still");
    draw(&mut a, &ctx, SIZE, vec![press(false, to)]);
    assert!(a.value_strip_keys().is_empty(), "the release shows nothing");
}

/// Dropping the tool takes the strip away at once.
#[test]
fn dropping_the_tool_hides_it() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    a.run(Command::Drop);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.value_strip_keys().is_empty());
}

/// Every editor tool: whatever number a drag of `button` in the view
/// changes shows in the strip. At least `expected` tools have one.
fn every_tools_drag_shows_its_values(button: PointerButton, expected: usize) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut silent = Vec::new();
    let mut shown = Vec::new();
    for tool in Tool::ALL {
        let Some(mut a) = started(|a| a.activate(tool)) else {
            panic!("{tool:?} didn't start");
        };
        draw(&mut a, &ctx, SIZE, vec![]);
        let from = open_space(&a);
        let press = |pos, pressed| Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
        draw(&mut a, &ctx, SIZE, vec![press(from, true)]);
        let start = a.value_strip_numbers();
        for k in 1..=4 {
            let at = from + vec2(15., -12.) * k as f32;
            draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
        }
        let end = a.value_strip_numbers();
        let changed = end
            .iter()
            .any(|(k, v)| start.iter().any(|(old_key, old)| old_key == k && old != v));
        let labels = a.value_strip_labels();
        if changed && labels.is_empty() {
            silent.push(format!("{tool:?}"));
        }
        if !labels.is_empty() {
            shown.push(format!("{tool:?}: {}", labels.join(", ")));
        }
    }
    println!("{}", shown.join("\n"));
    assert!(silent.is_empty(), "no strip: {silent:?}");
    assert!(shown.len() >= expected, "only {}: {shown:?}", shown.len());
}

#[test]
fn every_tools_left_drag_shows_its_values() {
    every_tools_drag_shows_its_values(PointerButton::Primary, 35);
}

#[test]
fn every_tools_middle_drag_shows_its_values() {
    every_tools_drag_shows_its_values(PointerButton::Middle, 10);
}

#[test]
fn every_tools_right_drag_shows_its_values() {
    every_tools_drag_shows_its_values(PointerButton::Secondary, 10);
}

fn labels_after_drag(a: &mut Operandi, ctx: &Context, from: Pos2, to: Pos2) -> Vec<String> {
    haul(a, ctx, PointerButton::Primary, from, to, Modifiers::NONE);
    a.value_strip_labels()
}

/// MH-30: Move, Rotate and Scale show all three axes in X, Y, Z order,
/// whichever the drag changes, each with its full name.
#[test]
fn move_rotate_and_scale_show_all_three_axes() {
    let ctx = Context::default();
    theme::install(&ctx);
    for tool in [Tool::Move, Tool::Rotate, Tool::Scale, Tool::Transform] {
        let mut a = started(|a| a.activate(tool)).unwrap();
        draw(&mut a, &ctx, SIZE, vec![]);
        let from = open_space(&a);
        let labels = labels_after_drag(&mut a, &ctx, from, from + vec2(50., 0.));
        let group = labels[0].strip_suffix(" X").expect("X first");
        let expected = ["X", "Y", "Z"].map(|axis| format!("{group} {axis}"));
        assert_eq!(labels, expected, "{tool:?}");
    }
}

/// MH-40, MH-42: one row, all boxes at one height and inside the view, also
/// in a narrow one.
#[test]
fn the_boxes_stand_in_one_row_inside_the_view() {
    let ctx = Context::default();
    theme::install(&ctx);
    for size in [SIZE, vec2(900., 640.)] {
        let mut a = started(|a| a.activate(Tool::Move)).unwrap();
        a.toggle_maximized(a.active_view);
        draw(&mut a, &ctx, size, vec![]);
        draw(&mut a, &ctx, size, vec![]);
        let view = a.view_rects[&a.active_view];
        let from = view.left_center() + vec2(12., 0.);
        let press = |pressed, at| crate::tests::pointer(at, pressed, Modifiers::NONE);
        draw(&mut a, &ctx, size, vec![Event::PointerMoved(from)]);
        draw(&mut a, &ctx, size, vec![press(true, from)]);
        for k in 1..=3 {
            let at = from + vec2(12., -6.) * k as f32;
            draw(&mut a, &ctx, size, vec![Event::PointerMoved(at)]);
        }
        let to = from + vec2(36., -18.);
        draw(&mut a, &ctx, size, vec![press(false, to)]);
        draw(&mut a, &ctx, size, vec![]);
        let layer = egui::LayerId::new(egui::Order::Foreground, Id::new("value-strip"));
        let boxes: Vec<Rect> = crate::numeric_tab::fields_in_layer(&ctx, layer)
            .into_iter()
            .map(|id| ctx.read_response(id).unwrap().rect)
            .collect();
        assert_eq!(boxes.len(), 3, "{size:?}");
        for pair in boxes.windows(2) {
            assert_eq!(pair[0].top(), pair[1].top());
            assert!(pair[0].right() < pair[1].left());
        }
        for field in boxes {
            assert!(view.contains_rect(field), "{field:?} in {view:?}");
        }
    }
}

/// MH-31: a new drag shows its own values, none left from the last one.
#[test]
fn a_new_drag_shows_only_its_own_values() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    assert_eq!(a.value_strip_keys(), ["inset", "shift"]);
    let from = open_space(&a);
    let to = from + vec2(60., 0.);
    haul(
        &mut a,
        &ctx,
        PointerButton::Secondary,
        from,
        to,
        Modifiers::NONE,
    );
    assert_eq!(a.value_strip_labels(), ["Segments"]);
}

/// MH-26: the wheel over the strip zooms the view under it.
#[test]
fn the_wheel_over_it_zooms_the_view() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    draw(&mut a, &ctx, SIZE, vec![]);
    let on = *a.overlay_rects.last().expect("the strip is drawn");
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(on.center())]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.pointer_on_value_strip(&ctx).is_some());
    let before = a.camera.distance;
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0., 100.),
        modifiers: Modifiers::NONE,
    };
    draw(&mut a, &ctx, SIZE, vec![wheel]);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert!(a.camera.distance != before);
}

/// A click that changes a number (a curve's new point) isn't a drag, and
/// the panel's own field stays the one the app knows by name.
#[test]
fn a_click_shows_nothing_and_the_panel_keeps_its_field() {
    let ctx = Context::default();
    let a = bevel_dragged(&ctx);
    let strip = *a.overlay_rects.last().expect("the strip is drawn");
    assert!(!strip.contains_rect(a.field_rects["inset"]));

    let mut a = started(|a| a.activate(Tool::Move)).unwrap();
    draw(&mut a, &ctx, SIZE, vec![]);
    let at = open_space(&a);
    let press = |pressed| crate::tests::pointer(at, pressed, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(&mut a, &ctx, SIZE, vec![press(true)]);
    a.editor.session.live.as_mut().unwrap().params.delta.x += 1.;
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![press(false)]);
    assert!(a.value_strip_keys().is_empty());
}

/// A left drag on every handle each tool shows: when it changes any of the
/// tool's settings, the strip shows. In four parts, side by side (together
/// they took 40 s or more, 2026-12-27).
#[test]
fn every_handle_drag_shows_its_values() {
    handle_drags_show_their_values(0);
}
#[test]
fn every_handle_drag_shows_its_values_part_2() {
    handle_drags_show_their_values(1);
}
#[test]
fn every_handle_drag_shows_its_values_part_3() {
    handle_drags_show_their_values(2);
}
#[test]
fn every_handle_drag_shows_its_values_part_4() {
    handle_drags_show_their_values(3);
}

/// Every fourth tool, starting at `part`.
fn handle_drags_show_their_values(part: usize) {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut silent = Vec::new();
    let mut shown = Vec::new();
    for tool in Tool::ALL.into_iter().skip(part).step_by(4) {
        let begin = |warm: bool| {
            let mut a = started(|a| a.activate(tool)).unwrap();
            draw(&mut a, &ctx, SIZE, vec![]);
            if warm {
                let from = open_space(&a);
                let to = from + vec2(30., -24.);
                haul(
                    &mut a,
                    &ctx,
                    PointerButton::Primary,
                    from,
                    to,
                    Modifiers::NONE,
                );
            }
            draw(&mut a, &ctx, SIZE, vec![]);
            a
        };
        let mut probe = begin(false);
        let mut warm = false;
        if probe.handles(probe.viewport_rect).is_empty() {
            // A shape that isn't drawn yet has none.
            warm = true;
            probe = begin(true);
        }
        for (id, _, at, name) in probe.handles(probe.viewport_rect) {
            let mut a = begin(warm);
            if !a.viewport_rect.contains(at) {
                continue;
            }
            let params = |a: &Operandi| a.editor.session.live.as_ref().map(|l| l.params.clone());
            let before = params(&a);
            haul(
                &mut a,
                &ctx,
                PointerButton::Primary,
                at,
                at + vec2(35., -28.),
                Modifiers::NONE,
            );
            let row = format!("{tool:?} #{id} {name}");
            let labels = a.value_strip_labels();
            if !labels.is_empty() {
                shown.push(format!("{row}: {}", labels.join(", ")));
            } else if params(&a) != before {
                silent.push(row);
            }
        }
    }
    println!("SHOWN {}\n{}", shown.len(), shown.join("\n"));
    assert!(silent.is_empty(), "no strip: {silent:#?}");
}

/// Jason, 2026-12-24: after a drag along Z, Tab opens Z, then goes on.
#[test]
fn tab_opens_the_axis_just_dragged() {
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = started(|a| a.activate(Tool::Move)).unwrap();
    draw(&mut a, &ctx, SIZE, vec![]);
    let handles = a.handles(a.viewport_rect);
    let (from, at) = handles
        .iter()
        .find(|h| h.0 == 2)
        .map(|h| (h.1, h.2))
        .expect("the Z arrow");
    let to = at + (at - from).normalized() * 40.;
    haul(
        &mut a,
        &ctx,
        PointerButton::Primary,
        at,
        to,
        Modifiers::NONE,
    );
    assert_eq!(a.value_strip_keys(), ["delta0", "delta1", "delta2"]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    draw(&mut a, &ctx, SIZE, vec![Event::Text("0.75".into())]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let numbers = a.value_strip_numbers();
    let value = |axis| {
        let name = format!("delta{axis}");
        let found = numbers.iter().find(|(k, _)| k.contains(&name));
        found.unwrap_or_else(|| panic!("{name} in {numbers:?}")).1
    };
    assert_eq!([0, 1, 2].map(value), [0., 0., 0.75], "{}", a.status);
}

/// A drag on a Mesh Stack step's own handles, no tool on: its values show
/// and can be typed.
#[test]
fn a_mesh_stack_steps_handle_drag_shows_its_values() {
    use crate::viewport::meshop_handles::OpHandle;
    let ctx = Context::default();
    theme::install(&ctx);
    let mut a = Operandi::empty();
    a.run(Command::NewMesh);
    a.run(Command::MeshOpCreate("prim.cylinder.item".into()));
    draw(&mut a, &ctx, SIZE, vec![]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let at = |a: &Operandi, handle| {
        let handles = a.meshop_handles(r);
        let (p, _) = handles.iter().find(|h| h.1 == handle).unwrap();
        a.camera.project(*p, r).unwrap().0
    };
    let size = at(&a, OpHandle::Size(1));
    haul(
        &mut a,
        &ctx,
        PointerButton::Primary,
        size,
        size - vec2(0., 40.),
        Modifiers::NONE,
    );
    assert_eq!(a.value_strip_keys(), ["sizeY"], "{}", a.status);
    assert_eq!(a.value_strip_labels(), ["Radius Y"]);
    // A click opens the whole number, not the short one shown.
    let size_y = |a: &Operandi| a.selected_primitive_op().unwrap().1["sizeY"].as_f64();
    let dragged = size_y(&a).unwrap();
    let strip = *a.overlay_rects.last().expect("the strip is drawn");
    let value = strip.center() - vec2(0., 6.);
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(value)]);
    for pressed in [true, false] {
        let press = Event::PointerButton {
            pos: value,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        draw(&mut a, &ctx, SIZE, vec![press]);
    }
    assert!(focused(&ctx), "the click opened it");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let kept = size_y(&a).unwrap();
    assert!((kept - dragged).abs() < 1e-5, "{dragged} became {kept}");
    draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
    assert!(focused(&ctx));
    draw(&mut a, &ctx, SIZE, vec![Event::Text("0.4".into())]);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
    draw(&mut a, &ctx, SIZE, vec![]);
    let (_, values) = a.selected_primitive_op().unwrap();
    assert_eq!(values["sizeY"].as_f64(), Some(0.4));
}

/// Cone, Ellipsoid, Torus and Capsule: drawing one shows its numbers.
#[test]
fn drawing_a_session_shape_shows_its_values() {
    let ctx = Context::default();
    theme::install(&ctx);
    for tool in ["Cone", "Ellipsoid", "Torus", "Capsule"] {
        let mut a = Operandi::empty();
        a.run(Command::NewMesh);
        a.execute(tool);
        draw(&mut a, &ctx, SIZE, vec![]);
        draw(&mut a, &ctx, SIZE, vec![]);
        let from = a.viewport_rect.center();
        let to = from + vec2(80., 60.);
        haul(
            &mut a,
            &ctx,
            PointerButton::Primary,
            from,
            to,
            Modifiers::NONE,
        );
        println!("{tool}: {:?}", a.value_strip_labels());
        assert!(!a.value_strip_keys().is_empty(), "{tool}: {}", a.status);
    }
}

/// The hint line gives way to the strip and comes back.
#[test]
fn the_hint_line_gives_way() {
    let ctx = Context::default();
    let mut a = bevel_dragged(&ctx);
    let strip = *a.overlay_rects.last().expect("the strip is drawn");
    a.drawing_view = a.active_view;
    assert!(a.opacity_beside_value_strip(strip) < 1.);
    let away = strip.translate(vec2(0., -200.));
    assert_eq!(a.opacity_beside_value_strip(away), 1.);
    a.age_value_strip(HOLD_SECONDS + FADE_SECONDS + 0.1);
    draw(&mut a, &ctx, SIZE, vec![]);
    assert_eq!(a.opacity_beside_value_strip(strip), 1.);
}

/// A drag on the handles of a Mesh Stack step's falloff, whatever the
/// step: its point shows and can be typed.
#[test]
fn a_mesh_stack_falloffs_handle_drag_shows_its_values() {
    use crate::viewport::meshop_handles::OpHandle;
    let ctx = Context::default();
    theme::install(&ctx);
    for kind in ["linear", "radial", "cylinder"] {
        let begin = || {
            let mut a = Operandi::empty();
            a.run(Command::NewMesh);
            a.run(Command::MeshOpCreate("xfrm.jitter.item".into()));
            a.run_command_line(&format!("meshop.falloffAdd type:{kind}"));
            draw(&mut a, &ctx, SIZE, vec![]);
            draw(&mut a, &ctx, SIZE, vec![]);
            a
        };
        let probe = begin();
        let r = probe.viewport_rect;
        let mut tried = 0;
        for (n, (p, handle)) in probe.meshop_handles(r).into_iter().enumerate() {
            assert!(matches!(handle, OpHandle::Falloff(_)));
            let mut a = begin();
            let at = a.camera.project(p, r).unwrap().0;
            let values = |a: &Operandi| a.value_strip_numbers();
            let before = values(&a);
            haul(
                &mut a,
                &ctx,
                PointerButton::Primary,
                at,
                at + vec2(30., -45.),
                Modifiers::NONE,
            );
            if values(&a) == before {
                continue;
            }
            tried += 1;
            let keys = a.value_strip_keys();
            assert!(!keys.is_empty(), "{kind} handle {n}");
            draw(&mut a, &ctx, SIZE, vec![key(Key::Tab)]);
            assert!(focused(&ctx), "{kind} handle {n}");
            draw(&mut a, &ctx, SIZE, vec![Event::Text("0.4".into())]);
            draw(&mut a, &ctx, SIZE, vec![key(Key::Enter)]);
            draw(&mut a, &ctx, SIZE, vec![]);
            let typed = values(&a).iter().any(|(_, v)| (*v - 0.4).abs() < 1e-9);
            assert!(typed, "{kind} handle {n}: {:?} {}", values(&a), a.status);
        }
        assert!(tried > 1, "{kind}: {tried}");
    }
}
