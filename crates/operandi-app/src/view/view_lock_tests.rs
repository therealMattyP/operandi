//! Locked flat views (LV-01..37).
use super::view_lock::COMMAND;
use crate::camera::{Camera, MIN_DISTANCE, View};
use crate::tests::{box_app, draw, draw_held, key, pointer};
use crate::viewport_buttons::Corner;
use crate::*;
use glam::{DVec3, dvec3};

const SIZE: Vec2 = vec2(1440., 900.);

fn frame(a: &mut Operandi, ctx: &Context) {
    draw(a, ctx, SIZE, vec![]);
}

/// A quad (two rows, two columns) showing `types`; returns their keys.
fn quad(types: [View; 4]) -> (Operandi, Context, [u32; 4]) {
    let mut a = box_app();
    let ctx = Context::default();
    frame(&mut a, &ctx);
    a.toggle_maximized(a.active_view);
    let keys: [u32; 4] = a.views.viewports().try_into().unwrap();
    for (key, view) in keys.into_iter().zip(types) {
        a.activate_view(key);
        a.camera = Camera {
            view,
            ..Camera::default()
        };
    }
    for _ in 0..3 {
        frame(&mut a, &ctx);
    }
    (a, ctx, keys)
}

fn click(a: &mut Operandi, ctx: &Context, view: u32, held: Modifiers) {
    let at = a.corner.rects[&(view, Corner::Lock)].center();
    draw_held(a, ctx, SIZE, vec![Event::PointerMoved(at)], held);
    draw_held(a, ctx, SIZE, vec![pointer(at, true, held)], held);
    draw_held(a, ctx, SIZE, vec![pointer(at, false, held)], held);
    frame(a, ctx);
}

fn lock(a: &mut Operandi, ctx: &Context, view: u32) {
    click(a, ctx, view, Modifiers::NONE);
    assert!(a.cameras[&view].lock.is_some(), "{}", a.status);
}

/// Navigate `view` by `change`, then let the others follow.
fn navigate(a: &mut Operandi, ctx: &Context, view: u32, change: impl FnOnce(&mut Camera)) {
    a.activate_view(view);
    change(&mut a.camera);
    frame(a, ctx);
}

/// World units per point.
fn scale(a: &Operandi, view: u32) -> f64 {
    let c = &a.cameras[&view];
    c.distance / (f64::from(a.view_rects[&view].height()) * c.lens)
}

#[track_caller]
fn near(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-9 * b.abs().max(1.), "{a} is not {b}");
}

#[track_caller]
fn at(a: &Operandi, view: u32, target: DVec3) {
    let now = a.cameras[&view].target;
    assert!(now.distance(target) < 1e-9, "{now} is not {target}");
}

const TYPES: [View; 4] = [View::Top, View::Front, View::Right, View::Left];

#[test]
fn only_flat_views_have_the_button_and_it_leads_the_row() {
    let (mut a, ctx, keys) = quad([View::Perspective, View::Orthographic, View::Top, View::Back]);
    let has = |a: &Operandi, key| a.corner.rects.contains_key(&(key, Corner::Lock));
    assert_eq!(keys.map(|k| has(&a, k)), [false, false, true, true]);
    let pan = a.corner.rects[&(keys[2], Corner::Pan)];
    assert!(a.corner.rects[&(keys[2], Corner::Lock)].right() <= pan.left());
    // LV-02: the others don't move with the view type.
    navigate(&mut a, &ctx, keys[2], |c| c.view = View::Perspective);
    frame(&mut a, &ctx);
    assert!(!has(&a, keys[2]));
    let zoom = a.corner.rects[&(keys[2], Corner::Zoom)];
    navigate(&mut a, &ctx, keys[2], |c| c.view = View::Top);
    frame(&mut a, &ctx);
    assert_eq!(a.corner.rects[&(keys[2], Corner::Zoom)], zoom);
    // The command says why it can't.
    a.activate_view(keys[0]);
    a.execute(COMMAND);
    assert!(a.camera.lock.is_none());
    assert!(a.status.contains("Only Top"), "{}", a.status);
    assert!(a.line_state(COMMAND).unwrap().unavailable.is_some());
}

#[test]
fn locked_views_zoom_together_and_pan_on_shared_axes() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, right, free] = keys;
    let undo = a.editor.history.undo.len();
    for key in [top, front, right] {
        lock(&mut a, &ctx, key);
    }
    let before = [top, front, right].map(|k| a.cameras[&k].distance);
    let still = a.cameras[&free].clone();
    navigate(&mut a, &ctx, front, |c| {
        c.distance *= 0.5;
        c.target += dvec3(2., 3., 0.);
    });
    for (key, d) in [top, front, right].into_iter().zip(before) {
        near(a.cameras[&key].distance, d * 0.5);
    }
    at(&a, top, dvec3(2., 0., 0.));
    at(&a, right, dvec3(0., 3., 0.));
    assert_eq!(a.cameras[&free], still, "unlocked views never move");
    // LV-12: the unlocked one moves nothing.
    let locked = a.cameras[&top].clone();
    navigate(&mut a, &ctx, free, |c| c.target.z += 5.);
    assert_eq!(a.cameras[&top], locked);
    assert_eq!(a.editor.history.undo.len(), undo, "never an undo step");
}

#[test]
fn a_mirrored_view_follows_the_world_point() {
    let (mut a, ctx, keys) = quad([View::Front, View::Back, View::Top, View::Left]);
    lock(&mut a, &ctx, keys[0]);
    lock(&mut a, &ctx, keys[1]);
    navigate(&mut a, &ctx, keys[0], |c| c.target += dvec3(1., -2., 0.));
    at(&a, keys[1], dvec3(1., -2., 0.));
}

#[test]
fn the_header_pan_and_the_wheel_move_the_others_and_esc_puts_them_back() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, ..] = keys;
    lock(&mut a, &ctx, top);
    lock(&mut a, &ctx, front);
    let before = [top, front].map(|k| a.cameras[&k].clone());
    let start = a.corner.rects[&(front, Corner::Pan)].center();
    draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(start)]);
    let press = pointer(start, true, Modifiers::NONE);
    draw(&mut a, &ctx, SIZE, vec![press]);
    for _ in 0..3 {
        let to = start + vec2(30., 20.);
        draw(&mut a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    }
    assert!((a.cameras[&top].target.x - before[0].target.x).abs() > 0.01);
    near(a.cameras[&top].target.x, a.cameras[&front].target.x);
    draw(&mut a, &ctx, SIZE, vec![key(Key::Escape)]);
    frame(&mut a, &ctx);
    for (key, c) in [top, front].into_iter().zip(&before) {
        at(&a, key, c.target);
        near(a.cameras[&key].distance, c.distance);
    }
    draw(
        &mut a,
        &ctx,
        SIZE,
        vec![pointer(start, false, Modifiers::NONE)],
    );
    // The wheel's zoom about the pointer: its pan part counts too.
    let r = a.view_rects[&front];
    a.activate_view(front);
    a.wheel_zoom(Some(r.center() + vec2(80., 40.)), 120., r);
    frame(&mut a, &ctx);
    assert_ne!(a.cameras[&front].distance, before[1].distance);
    near(scale(&a, top), scale(&a, front));
    assert!(a.cameras[&front].target.x.abs() > 1e-6);
    near(a.cameras[&top].target.x, a.cameras[&front].target.x);
}

#[test]
fn a_click_jumps_and_a_modified_click_does_not() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, right, _] = keys;
    navigate(&mut a, &ctx, top, |c| {
        c.target = dvec3(4., 9., -3.);
        c.distance = 20.;
    });
    let start = a.cameras[&top].clone();
    lock(&mut a, &ctx, top);
    at(&a, top, start.target);
    near(a.cameras[&top].distance, start.distance);
    // Front takes the zoom and X; no locked view shows Y; Z is its depth.
    navigate(&mut a, &ctx, front, |c| c.target = dvec3(1., 2., 7.));
    lock(&mut a, &ctx, front);
    at(&a, front, dvec3(4., 2., 7.));
    near(scale(&a, front), scale(&a, top));
    // Cmd/Ctrl+click: from where it is, and it keeps its offset (LV-15).
    navigate(&mut a, &ctx, right, |c| c.target = dvec3(0., 50., 60.));
    let own = a.cameras[&right].clone();
    click(&mut a, &ctx, right, Modifiers::COMMAND);
    let locked = &a.cameras[&right];
    assert!(locked.lock.is_some());
    assert_eq!((locked.target, locked.distance), (own.target, own.distance));
    let ratio = scale(&a, right) / scale(&a, front);
    for step in 0..40 {
        navigate(&mut a, &ctx, front, |c| {
            c.target.y += 0.25;
            c.distance *= if step % 2 == 0 { 1.1 } else { 0.95 };
        });
    }
    at(&a, right, dvec3(0., 60., 60.));
    near(scale(&a, right) / scale(&a, front), ratio);
    // Any click unlocks, in place (LV-06).
    let place = a.cameras[&right].target;
    click(&mut a, &ctx, right, Modifiers::COMMAND);
    assert!(a.cameras[&right].lock.is_none());
    at(&a, right, place);
}

#[test]
fn the_jump_takes_each_axis_from_the_view_navigated_last() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, right, _] = keys;
    lock(&mut a, &ctx, top);
    click(&mut a, &ctx, front, Modifiers::COMMAND);
    navigate(&mut a, &ctx, top, |c| c.target = dvec3(1., 0., 5.));
    // Front was locked last, but Top moved last.
    a.activate_view(right);
    a.execute(COMMAND);
    frame(&mut a, &ctx);
    at(&a, right, dvec3(0., 0., 5.));
    near(scale(&a, right), scale(&a, top));
    assert!(a.line_state(COMMAND).unwrap().on);
    a.execute(&format!("{COMMAND} value:false"));
    assert!(a.camera.lock.is_none());
    a.camera.target.z = 8.;
    a.execute(&format!("{COMMAND} true jump:false"));
    assert_eq!(a.camera.target.z, 8.);
    a.execute(&format!("{COMMAND} sideways"));
    assert!(a.status.starts_with("Use "), "{}", a.status);
}

#[test]
fn every_locked_view_stops_at_the_first_limit() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, ..] = keys;
    navigate(&mut a, &ctx, top, |c| c.distance = MIN_DISTANCE * 4.);
    click(&mut a, &ctx, top, Modifiers::COMMAND);
    click(&mut a, &ctx, front, Modifiers::COMMAND);
    let before = a.cameras[&front].distance;
    navigate(&mut a, &ctx, front, |c| {
        c.distance /= 16.;
        // Zoom at Cursor's pan: 15/16 of the way to the point at X 1.
        c.target.x += 15. / 16.;
    });
    near(a.cameras[&top].distance, MIN_DISTANCE);
    near(a.cameras[&front].distance, before / 4.);
    near(a.cameras[&front].target.x, 0.75);
    near(a.cameras[&top].target.x, 0.75);
}

#[test]
fn maximise_and_resizing_move_no_view_and_hidden_views_follow() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, ..] = keys;
    lock(&mut a, &ctx, top);
    lock(&mut a, &ctx, front);
    let (kept, top_before) = (scale(&a, front), a.cameras[&top].clone());
    let small = a.view_rects[&front].height();
    a.toggle_maximized(front);
    frame(&mut a, &ctx);
    frame(&mut a, &ctx);
    assert!(a.view_rects[&front].height() > small * 1.5);
    near(scale(&a, front), kept);
    assert_eq!(a.cameras[&top].distance, top_before.distance);
    // LV-31: Top is hidden now, and still follows.
    navigate(&mut a, &ctx, front, |c| {
        c.distance *= 2.;
        c.target.x = 6.;
    });
    near(a.cameras[&top].distance, top_before.distance * 2.);
    a.toggle_maximized(front);
    frame(&mut a, &ctx);
    frame(&mut a, &ctx);
    near(scale(&a, front), kept * 2.);
    near(scale(&a, top), kept * 2.);
    at(&a, top, dvec3(6., 0., 0.));
    // LV-30: a shorter window.
    let free = a.cameras[&keys[3]].distance;
    for _ in 0..3 {
        draw(&mut a, &ctx, vec2(1440., 700.), vec![]);
    }
    near(scale(&a, front), kept * 2.);
    near(scale(&a, top), kept * 2.);
    assert_eq!(a.cameras[&keys[3]].distance, free, "unlocked: as before");
}

#[test]
fn unequal_panes_share_the_scale_not_the_distance() {
    let mut a = box_app();
    let ctx = Context::default();
    frame(&mut a, &ctx);
    a.split_view();
    let [left, right]: [u32; 2] = a.views.viewports().try_into().unwrap();
    if let Some(root) = a.views.main.root
        && let Some(egui_tiles::Tile::Container(egui_tiles::Container::Linear(split))) =
            a.views.main.tiles.get_mut(root)
    {
        split.dir = egui_tiles::LinearDir::Vertical;
        let first = split.children[0];
        split.shares.set_share(first, 3.);
    }
    for (key, view) in [(left, View::Front), (right, View::Top)] {
        navigate(&mut a, &ctx, key, |c| c.view = view);
    }
    frame(&mut a, &ctx);
    let tall = |a: &Operandi, k: u32| a.view_rects[&k].height();
    assert!(tall(&a, left) > tall(&a, right) * 1.5);
    lock(&mut a, &ctx, left);
    lock(&mut a, &ctx, right);
    near(scale(&a, left), scale(&a, right));
    assert!(a.cameras[&left].distance > a.cameras[&right].distance * 1.5);
    navigate(&mut a, &ctx, right, |c| c.distance *= 3.);
    near(scale(&a, left), scale(&a, right));
}

#[test]
fn another_flat_type_jumps_and_any_other_type_unlocks() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, right, _] = keys;
    lock(&mut a, &ctx, top);
    navigate(&mut a, &ctx, top, |c| c.target = dvec3(3., 0., 4.));
    a.activate_view(right);
    a.execute(&format!("{COMMAND} jump:false"));
    a.camera.target = dvec3(9., 1., -9.);
    frame(&mut a, &ctx);
    navigate(&mut a, &ctx, top, |c| c.target = dvec3(3., 0., 4.));
    // Right becomes Front: X from Top, Y (shown by no other) stays.
    a.activate_view(right);
    let depth = a.camera.target.z;
    a.choose_view_type(Some(View::Front));
    frame(&mut a, &ctx);
    assert!(a.camera.lock.is_some());
    at(&a, right, dvec3(3., 1., depth));
    a.choose_view_type(Some(View::Perspective));
    frame(&mut a, &ctx);
    assert!(a.camera.lock.is_none());
    a.choose_view_type(Some(View::Front));
    frame(&mut a, &ctx);
    assert!(a.camera.lock.is_none(), "off until locked again");
    assert!(a.cameras[&front].lock.is_none());
}

#[test]
fn a_split_view_starts_unlocked() {
    let (mut a, ctx, keys) = quad(TYPES);
    lock(&mut a, &ctx, keys[0]);
    a.activate_view(keys[0]);
    a.split_view();
    assert!(a.camera.lock.is_none());
    assert_eq!(a.camera.view, View::Top);
    assert!(a.cameras[&keys[0]].lock.is_some());
}

#[test]
fn another_scene_is_not_moved() {
    let (mut a, ctx, keys) = quad(TYPES);
    let [top, front, ..] = keys;
    lock(&mut a, &ctx, top);
    lock(&mut a, &ctx, front);
    navigate(&mut a, &ctx, front, |c| c.target.x = 2.);
    let first = a.cameras.clone();
    a.new_scene_tab();
    frame(&mut a, &ctx);
    navigate(&mut a, &ctx, front, |c| c.target.x = 40.);
    a.switch_scene(0);
    frame(&mut a, &ctx);
    for key in [top, front] {
        assert_eq!(a.cameras[&key].target, first[&key].target);
        assert_eq!(a.cameras[&key].distance, first[&key].distance);
        assert!(a.cameras[&key].lock.is_some());
    }
}

/// LV-35: a layout slot keeps the lock; one without it opens unlocked.
#[test]
fn the_layout_keeps_the_lock_and_an_old_one_opens_unlocked() {
    let (mut a, ctx, keys) = quad(TYPES);
    navigate(&mut a, &ctx, keys[0], |c| c.target.x = 2.);
    let pane = operandi_layout::Pane::Viewport(keys[0]);
    let old = a.view_slot(pane);
    assert!(old.settings["camera"].get("locked").is_none());
    assert!(crate::layouts::camera_from_slot(&old).lock.is_none());
    lock(&mut a, &ctx, keys[0]);
    let saved = a.view_slot(pane);
    let opened = crate::layouts::camera_from_slot(&saved);
    assert!(opened.lock.is_some());
    assert_eq!(opened.target, a.cameras[&keys[0]].target);
    // Opening it moves neither it nor the others.
    lock(&mut a, &ctx, keys[1]);
    let other = a.cameras[&keys[1]].clone();
    navigate(&mut a, &ctx, keys[0], |c| {
        *c = Camera {
            distance: 11.,
            ..opened
        }
    });
    frame(&mut a, &ctx);
    assert_eq!(a.cameras[&keys[0]].distance, 11.);
    assert_eq!(a.cameras[&keys[1]].target, other.target);
    assert_eq!(a.cameras[&keys[1]].distance, other.distance);
}
