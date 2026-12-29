//! Element Move's Position rows and its handle (EMV-31..37), through real
//! pointer events and the panel's own fields.
use super::tweak_tests::{SIZE, drag, grid_app, metres_per_pixel, point, screen, world_point};
use crate::tests::{draw, pointer};
use crate::viewport::FREE_HANDLE;
use crate::*;

fn click(a: &mut Operandi, ctx: &Context, at: Pos2) {
    draw(a, ctx, SIZE, vec![Event::PointerMoved(at)]);
    draw(a, ctx, SIZE, vec![pointer(at, true, Modifiers::NONE)]);
    draw(a, ctx, SIZE, vec![pointer(at, false, Modifiers::NONE)]);
}

fn shown(a: &Operandi) -> DVec3 {
    let p = <live_fields::LiveFields as crate::tool_form::ToolFields>::params(a);
    p.unwrap().params.delta
}

/// Types into Position, as the panel publishes a field.
fn type_position(a: &mut Operandi, axis: usize, value: f64) {
    use crate::tool_form::ToolFields;
    let mut p = live_fields::LiveFields::params(a).unwrap();
    p.params.delta[axis] = value;
    live_fields::LiveFields::publish(a, p).unwrap();
}

fn handle(a: &Operandi, id: usize) -> Option<(Pos2, Pos2)> {
    let all = a.handles(a.viewport_rect);
    all.into_iter().find(|h| h.0 == id).map(|h| (h.1, h.2))
}

fn at(a: &Operandi, x: i32, y: i32) -> DVec3 {
    world_point(a, point(x, y))
}

/// EMV-31, 32: the row shows the drag, and a typed value is the whole
/// offset of the same element.
#[test]
fn emv32_a_typed_position_is_the_whole_offset() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let from = screen(&a, DVec3::new(1., 1., 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    let dragged = 40. * metres_per_pixel(&a);
    assert!((shown(&a).x - dragged).abs() < 1e-6);
    type_position(&mut a, 0, 0.3);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1.3, 1., 0.), 1e-6));
    type_position(&mut a, 1, -0.5);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1.3, 0.5, 0.), 1e-6));
    assert_eq!(at(&a, 0, 1), DVec3::new(0., 1., 0.));
}

/// EMV-33, 34: a click moves nothing, holds the element and starts Position
/// at 0; with nothing held, typing moves nothing.
#[test]
fn emv33_a_click_holds_another_element_at_zero() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let start = a.editor.scene.clone();
    type_position(&mut a, 0, 1.);
    assert!(a.editor.scene == start);
    assert_eq!(shown(&a), DVec3::ZERO);
    assert!(handle(&a, 0).is_none());

    let from = screen(&a, DVec3::new(1., 1., 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    let moved = a.editor.scene.clone();
    let other = screen(&a, DVec3::new(-1., -1., 0.));
    click(&mut a, &ctx, other);
    assert!(a.editor.scene == moved);
    assert_eq!(shown(&a), DVec3::ZERO);
    assert_eq!(handle(&a, 0).unwrap().0, other);
    type_position(&mut a, 1, 0.25);
    assert!(at(&a, -1, -1).abs_diff_eq(DVec3::new(-1., -0.75, 0.), 1e-9));
    // One Undo takes the typing back, the next the drag; the click between
    // them isn't a step of its own.
    a.run(Command::Undo);
    assert!(a.editor.scene == moved);
    a.run(Command::Undo);
    assert!(a.editor.scene == start);
}

/// EMV-35: the handle sits on the clicked spot, and in the Center modes in
/// the element's middle.
#[test]
fn emv35_where_the_handle_sits() {
    for (mode, expected) in [
        (operandi_core::TweakMode::Polygon, DVec3::new(0.3, 0.6, 0.)),
        (
            operandi_core::TweakMode::PolygonCenter,
            DVec3::new(0.5, 0.5, 0.),
        ),
    ] {
        let (mut a, ctx) = grid_app(View::Front);
        a.activate(Tool::Tweak);
        let live = a.editor.session.live.as_mut().unwrap();
        live.params.tweak_options.mode = mode;
        let spot = screen(&a, DVec3::new(0.3, 0.6, 0.));
        click(&mut a, &ctx, spot);
        let (origin, _) = handle(&a, 0).unwrap();
        assert!(origin.distance(screen(&a, expected)) < 0.01, "{mode:?}");
    }
}

/// EMV-36: an arrow moves along its axis only, the middle box freely; both
/// add to the same Position.
#[test]
fn emv36_the_arrows_and_the_box() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let px = metres_per_pixel(&a);
    let (origin, tip) = handle(&a, 0).unwrap();
    let grip = origin + (tip - origin) * 0.8;
    drag(&mut a, &ctx, grip, grip + vec2(30., 25.));
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1. + 30. * px, 1., 0.), 1e-6));
    let (middle, _) = handle(&a, FREE_HANDLE).unwrap();
    drag(&mut a, &ctx, middle, middle + vec2(10., -20.));
    let offset = DVec3::new(40. * px, 20. * px, 0.);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1., 1., 0.) + offset, 1e-6));
    assert!(shown(&a).abs_diff_eq(offset, 1e-6));
    assert_eq!(at(&a, 0, 1), DVec3::new(0., 1., 0.));
}

/// EMV-37: Center Handle off takes away the middle box alone.
#[test]
fn emv37_center_handle() {
    let (mut a, ctx) = grid_app(View::Perspective);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let ids = |a: &Operandi| -> Vec<usize> {
        let all = a.handles(a.viewport_rect);
        all.iter().map(|h| h.0).collect()
    };
    let on = ids(&a);
    assert!(on.contains(&FREE_HANDLE));
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.tweak_options.center_handle = false;
    a.run(live_fields::configure(Tool::Tweak, p));
    let off: Vec<usize> = on.into_iter().filter(|&h| h != FREE_HANDLE).collect();
    assert_eq!(ids(&a), off);
}

/// New options wait for the next grab: moving the held element on, by
/// number or handle, keeps its weights and the panel's new values.
#[test]
fn options_changed_after_a_grab_are_for_the_next_one() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.tweak_options.range = 2.;
    a.run(live_fields::configure(Tool::Tweak, p));
    type_position(&mut a, 0, 0.4);
    let (origin, tip) = handle(&a, 1).unwrap();
    let grip = origin + (tip - origin) * 0.8;
    drag(&mut a, &ctx, grip, grip - vec2(0., 30.));
    assert!((at(&a, 1, 1).x - 1.4).abs() < 1e-9);
    assert_eq!(at(&a, 0, 1), DVec3::new(0., 1., 0.));
    assert_eq!(a.tweak_options().range, 2.);
}

/// EMV-40: an unselected element is held and shows its handle, but neither
/// a drag nor a typed Position moves it.
#[test]
fn emv40_an_unselected_element_is_held_but_stays() {
    let (mut a, ctx) = grid_app(View::Front);
    a.run(Command::Mode(Mode::Vertex));
    a.editor.scene.selection.vertices = vec![point(-2, -2)].into();
    a.activate(Tool::Tweak);
    let start = a.editor.scene.clone();
    let from = screen(&a, DVec3::new(1., 1., 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    assert!(a.editor.scene == start);
    assert!(handle(&a, 0).is_some());
    let mut p = a.editor.held_element_params().unwrap();
    p.delta.x = 1.;
    assert!(a.editor.dispatch(Command::AdjustTransformStep(p)).is_err());
    assert!(a.editor.scene == start);
}

/// EMV-41, 42: a falloff added on top mixes with the tool's own Range by
/// its own Mix Mode, with nothing cut off; the tool's own Mix Mode changes
/// nothing.
#[test]
fn emv42_an_added_falloff_mixes_by_its_own_mode() {
    use operandi_core::{Falloff, LinearFalloff, MixMode};
    // Own weights with Range 2 from the point (0, 0): 1, 0.5 one metre
    // away, 0 two metres away. The added one: 1 at x = -2, 0 at x = 2.
    let own = |x: f64, y: f64| 1. - x.hypot(y) / 2.;
    let added = |x: f64| (2. - x) / 4.;
    for (mix, expected) in [
        (MixMode::Multiply, [0.5, 0.125, 0.]),
        (MixMode::Add, [1.5, 0.75, 1.]),
        (MixMode::Subtract, [0.5, 0.25, -1.]),
        (MixMode::Max, [1., 0.5, 1.]),
        (MixMode::Min, [0.5, 0.25, 0.]),
    ] {
        let places = [(0, 0), (1, 0), (-2, 0)];
        for (k, &(x, y)) in places.iter().enumerate() {
            let (x, y) = (x as f64, y as f64);
            assert_eq!(mix.mix(own(x, y), added(x)), expected[k], "{mix:?}");
        }
        let (mut a, ctx) = grid_app(View::Front);
        let field = Falloff::Linear(LinearFalloff {
            start: DVec3::new(-2., 0., 0.),
            end: DVec3::new(2., 0., 0.),
            world: true,
            ..Default::default()
        });
        let ends = |a: &Operandi| {
            let f = a.editor.active_falloff().unwrap();
            let id = a.editor.scene.active().unwrap().id;
            f.weights(&a.editor.scene, id).unwrap()
        };
        a.activate(Tool::Tweak);
        a.run(Command::SpatialFalloff(Some(field)));
        a.run(Command::SpatialFalloffMix(mix));
        let start_is_one = ends(&a)[point(-2, 0) as usize] == 1.;
        assert!(start_is_one, "the falloff runs from Start to End");
        let live = a.editor.session.live.as_mut().unwrap();
        live.params.tweak_options.range = 2.;
        live.params.tweak_options.mix = MixMode::Max;
        let from = screen(&a, DVec3::ZERO);
        // Straight up: away from the falloff's own handles.
        drag(&mut a, &ctx, from, from - vec2(0., 40.));
        let dy = 40. * metres_per_pixel(&a);
        for (&(x, y), want) in places.iter().zip(expected) {
            let moved = (at(&a, x, y).y - y as f64) / dy;
            assert!((moved - want).abs() < 1e-6, "{mix:?} {x}: {moved}");
        }
    }
}

/// Topology Pen and Drag Snap still refuse a falloff.
#[test]
fn only_element_move_itself_takes_a_falloff() {
    let (mut a, _) = grid_app(View::Front);
    a.run(Command::SpatialFalloff(Some(
        operandi_core::Falloff::Linear(Default::default()),
    )));
    a.activate_snap_preset(crate::snaps_panel::SnapPreset::DragSnap);
    assert!(a.editor.session.live.is_none());
    assert!(a.status.contains("falloff"), "{}", a.status);
    a.activate(Tool::Tweak);
    assert!(a.editor.session.live.is_some(), "{}", a.status);
}

/// EMV-38: in a Center mode the element moves as far as the pointer does; it
/// doesn't jump its centre to the pointer.
#[test]
fn emv38_a_center_mode_drag_does_not_jump() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let live = a.editor.session.live.as_mut().unwrap();
    live.params.tweak_options.mode = operandi_core::TweakMode::PolygonCenter;
    let from = screen(&a, DVec3::new(0.3, 0.6, 0.));
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    let moved = DVec3::new(40. * metres_per_pixel(&a), 0., 0.);
    assert!(at(&a, 1, 1).abs_diff_eq(DVec3::new(1., 1., 0.) + moved, 1e-6));
}

/// Slip UVs, Normal or Morph changed after a grab end the hold: typing then
/// moves nothing and leaves the panel's new choice alone.
#[test]
fn a_changed_map_option_ends_the_hold() {
    let (mut a, ctx) = grid_app(View::Front);
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(1., 1., 0.));
    click(&mut a, &ctx, spot);
    let mut p = a.editor.session.live.as_ref().unwrap().params.clone();
    p.slip_uvs = true;
    a.run(live_fields::configure(Tool::Tweak, p));
    assert!(a.editor.held_element().is_none());
    type_position(&mut a, 0, 0.4);
    assert_eq!(at(&a, 1, 1), DVec3::new(1., 1., 0.));
    assert!(a.editor.session.live.as_ref().unwrap().params.slip_uvs);
}

/// `grid_app` in Items mode with Element Move on, and a second, unselected
/// grid 4.6 m to the right.
fn items_app() -> (Operandi, Context, u64, u64) {
    let (mut a, ctx) = grid_app(View::Front);
    let first = a.editor.scene.active().unwrap().id;
    let mesh = a.editor.scene.active().unwrap().mesh.clone();
    a.run(Command::NewMesh);
    let other = a.editor.scene.active_mut().unwrap();
    other.mesh = mesh;
    other.transform.translation.x = 4.6;
    let second = other.id;
    a.run(Command::Mode(Mode::Item));
    a.run(Command::SelectItem(Some(first)));
    a.activate(Tool::Tweak);
    (a, ctx, first, second)
}

fn place(a: &Operandi, id: u64) -> DVec3 {
    a.editor.scene.item(id).unwrap().transform.translation
}

/// EMV-51, 55: the selected item moves wherever the press lands. The handle
/// goes to the pressed spot on it, and stays with it after a press on
/// another item or on nothing.
#[test]
fn emv55_items_move_from_any_press() {
    let (mut a, ctx, first, second) = items_app();
    let selection = a.editor.scene.selection.clone();
    let px = metres_per_pixel(&a);
    let near = |a: &Operandi, expected: DVec3| {
        let (origin, _) = handle(a, 0).unwrap();
        origin.distance(screen(a, expected)) < 0.01
    };
    let spot = DVec3::new(0.3, 0.6, 0.);
    let from = screen(&a, spot);
    drag(&mut a, &ctx, from, from + vec2(40., 0.));
    let step = DVec3::new(40. * px, 0., 0.);
    assert!(place(&a, first).abs_diff_eq(step, 1e-6));
    assert!(near(&a, spot + step));
    assert!(shown(&a).abs_diff_eq(step, 1e-6));

    let on_other = screen(&a, DVec3::new(2.9, 0.6, 0.));
    drag(&mut a, &ctx, on_other, on_other - vec2(0., 20.));
    let step = step + DVec3::new(0., 20. * px, 0.);
    let now = place(&a, first);
    assert!(now.abs_diff_eq(step, 1e-6), "{now} {step} {}", a.status);
    assert!(near(&a, spot + step));

    let empty = screen(&a, DVec3::new(0., -3.2, 0.));
    drag(&mut a, &ctx, empty, empty + vec2(10., 0.));
    let step = step + DVec3::new(10. * px, 0., 0.);
    assert!(place(&a, first).abs_diff_eq(step, 1e-6));
    assert!(near(&a, spot + step));

    assert_eq!(place(&a, second), DVec3::new(4.6, 0., 0.));
    assert_eq!(a.editor.scene.selection, selection);
    assert_eq!(at(&a, 1, 1), DVec3::new(1., 1., 0.) + place(&a, first));
}

/// EMV-51: the first press can miss the item: it still moves, and shows no
/// handle until a press lands on it. A click then moves nothing.
#[test]
fn emv55_a_first_press_on_nothing() {
    let (mut a, ctx, first, _) = items_app();
    let px = metres_per_pixel(&a);
    let empty = screen(&a, DVec3::new(0., -3.2, 0.));
    drag(&mut a, &ctx, empty, empty + vec2(30., 0.));
    let moved = DVec3::new(30. * px, 0., 0.);
    assert!(place(&a, first).abs_diff_eq(moved, 1e-6));
    assert!(handle(&a, 0).is_none());
    let spot = screen(&a, DVec3::new(0.3, 0.6, 0.));
    click(&mut a, &ctx, spot);
    assert!(place(&a, first).abs_diff_eq(moved, 1e-6));
    assert_eq!(handle(&a, 0).unwrap().0, spot);
    a.run(Command::Undo);
    assert_eq!(place(&a, first), DVec3::ZERO);
}

/// EMV-55: the arrows run along the scene's axes on a turned item, and no
/// element lights up in Items mode.
#[test]
fn emv55_arrows_follow_the_scene() {
    let (mut a, ctx, first, _) = items_app();
    a.run(Command::Drop);
    let item = a.editor.scene.item_mut(first).unwrap();
    item.transform.rotation.z = 0.5;
    a.activate(Tool::Tweak);
    let spot = screen(&a, DVec3::new(0.3, 0.6, 0.));
    assert!(a.tweak_pick(spot, a.viewport_rect).is_none());
    click(&mut a, &ctx, spot);
    let (origin, tip) = handle(&a, 0).unwrap();
    assert!((tip.y - origin.y).abs() < 0.01);
    let grip = origin + (tip - origin) * 0.8;
    drag(&mut a, &ctx, grip, grip + vec2(30., 25.));
    let moved = DVec3::new(30. * metres_per_pixel(&a), 0., 0.);
    assert!(place(&a, first).abs_diff_eq(moved, 1e-6));
}
