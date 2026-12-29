//! Top, Front and the other fixed views keep their direction whatever is
//! dragged (#2097; VH-01, measured in Top, Front and Left).
use crate::camera::View;
use crate::input::NavigationKind;
use crate::tests::{box_app, draw};
use crate::*;

pub(crate) const FIXED: [View; 6] = [
    View::Top,
    View::Bottom,
    View::Front,
    View::Back,
    View::Right,
    View::Left,
];
const SIZE: Vec2 = vec2(1200., 800.);
const DRAG: Vec2 = vec2(150., 80.);

/// A real `mods` + `button` drag by `DRAG` from the view's centre: the
/// gesture it was while it ran, and how far on screen the point that was
/// under the press went.
fn drag(a: &mut Operandi, button: PointerButton, mods: Modifiers) -> (NavigationKind, Vec2) {
    let ctx = Context::default();
    draw(a, &ctx, SIZE, vec![]);
    let r = a.viewport_rect;
    let (from, to) = (r.center(), r.center() + DRAG);
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: mods,
    };
    let under = a.camera.target;
    draw(a, &ctx, SIZE, vec![Event::PointerMoved(from)]);
    draw(a, &ctx, SIZE, vec![press(from, true)]);
    draw(a, &ctx, SIZE, vec![Event::PointerMoved(from + DRAG / 2.)]);
    let Some(input::GestureKind::Navigate(kind)) = a.navigation.as_ref().map(|g| &g.kind) else {
        panic!("the drag navigates");
    };
    let kind = *kind;
    draw(a, &ctx, SIZE, vec![Event::PointerMoved(to)]);
    draw(a, &ctx, SIZE, vec![press(to, false)]);
    let now = a.camera.project(under, r).expect("in view").0;
    (kind, now - from)
}

fn orbit_drag(a: &mut Operandi) -> (NavigationKind, Vec2) {
    drag(a, PointerButton::Primary, Modifiers::ALT)
}

#[test]
fn an_orbit_drag_pans_a_fixed_view_with_the_pointer() {
    for trackball in [false, true] {
        for view in FIXED {
            let mut a = box_app();
            a.input_preferences.options.trackball = trackball;
            a.camera.view = view;
            let forward = a.camera.basis().3;
            let (kind, moved) = orbit_drag(&mut a);
            assert_eq!(a.camera.view, view, "trackball {trackball}");
            assert_eq!(a.camera.basis().3, forward);
            assert_eq!(kind, NavigationKind::Pan);
            assert!((moved - DRAG).length() < 0.1, "{view:?} moved {moved:?}");
        }
    }
}

#[test]
fn a_look_around_drag_leaves_a_fixed_view_alone() {
    for view in FIXED {
        let mut a = box_app();
        a.camera.view = view;
        let before = a.camera.placement();
        drag(&mut a, PointerButton::Secondary, Modifiers::ALT);
        assert_eq!(a.camera.view, view);
        assert_eq!(a.camera.placement(), before, "{view:?}");
    }
}

#[test]
fn the_free_views_still_turn() {
    for view in [View::Perspective, View::Orthographic] {
        let mut a = box_app();
        a.camera.view = view;
        let forward = a.camera.basis().3;
        let (kind, _) = orbit_drag(&mut a);
        assert_eq!(kind, NavigationKind::Orbit);
        assert_eq!(a.camera.view, view);
        assert!(a.camera.basis().3.dot(forward) < 0.99, "{view:?} turned");
    }
}
