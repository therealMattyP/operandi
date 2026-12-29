//! The 8 key: tap to switch Lasso Partial, hold for one lasso.
use crate::native::NumberKey;
use crate::tests::{box_app, pointer};
use crate::*;

fn key8(a: &mut Operandi, pressed: Option<bool>, events: Vec<Event>, allowed: bool, now: f64) {
    a.native_numbers = pressed
        .map(|pressed| NumberKey {
            digit: 8,
            keypad: false,
            pressed,
        })
        .into_iter()
        .collect();
    let input = RawInput {
        events,
        ..Default::default()
    };
    a.lasso_partial_frame(&input, allowed, now);
}

#[test]
fn a_tap_stays_on_until_the_next_tap() {
    let mut a = box_app();
    for on in [true, false] {
        key8(&mut a, Some(true), vec![], true, 1.);
        assert!(a.lasso_takes_partial());
        key8(&mut a, Some(false), vec![], true, 1.1);
        assert_eq!(a.lasso_takes_partial(), on);
    }
}

#[test]
fn holding_is_on_only_while_the_key_is_down() {
    let mut a = box_app();
    // A long press, with the system's key repeat.
    key8(&mut a, Some(true), vec![], true, 1.);
    key8(&mut a, Some(true), vec![], true, 2.9);
    assert!(a.lasso_takes_partial());
    key8(&mut a, Some(false), vec![], true, 3.);
    assert!(!a.lasso_takes_partial());
    // A quick lasso while it is down is a hold too.
    key8(&mut a, Some(true), vec![], true, 5.);
    let down = pointer(pos2(300., 300.), true, Modifiers::NONE);
    key8(&mut a, None, vec![down], true, 5.1);
    key8(&mut a, Some(false), vec![], true, 5.2);
    assert!(!a.lasso_takes_partial());
}

#[test]
fn typing_an_8_or_leaving_the_window_changes_nothing() {
    let mut a = box_app();
    key8(&mut a, Some(true), vec![], false, 1.);
    key8(&mut a, Some(false), vec![], false, 1.1);
    assert!(!a.lasso_takes_partial());
    key8(&mut a, Some(true), vec![], true, 2.);
    key8(&mut a, None, vec![Event::WindowFocused(false)], true, 2.1);
    key8(&mut a, Some(false), vec![], true, 2.2);
    assert!(!a.lasso_takes_partial());
}
