//! The canvas style's numbers: key focus, hit radii, wire widths, text
//! sizes and zoom limits. First drafted by a local model from a worked
//! example, then checked by hand and against seeded rule breaks.
use super::style::*;

/// Every combination of (hovered, focused, over_area), in a fixed order.
const ALL: [(bool, bool, bool); 8] = [
    (false, false, false),
    (false, false, true),
    (false, true, false),
    (false, true, true),
    (true, false, false),
    (true, false, true),
    (true, true, false),
    (true, true, true),
];

/// Which of `ALL` let keys reach a canvas with `keys`.
fn reaching(keys: KeyFocus) -> Vec<bool> {
    ALL.iter().map(|&(h, f, a)| keys.applies(h, f, a)).collect()
}

#[test]
fn hovered_keys_follow_only_the_pointer() {
    assert_eq!(
        reaching(KeyFocus::Hovered),
        vec![false, false, false, false, true, true, true, true]
    );
}

#[test]
fn focused_keys_reach_wherever_the_pointer_is() {
    assert_eq!(
        reaching(KeyFocus::HoveredOrFocused),
        vec![false, false, true, true, true, true, true, true]
    );
}

#[test]
fn focused_off_area_keys_stop_over_a_window_or_menu() {
    assert_eq!(
        reaching(KeyFocus::HoveredOrFocusedOffAreas),
        vec![false, false, true, false, true, true, true, true]
    );
}

#[test]
fn a_screen_hit_radius_ignores_the_zoom() {
    let radius = HitRadius::Screen(8.0);
    assert_eq!(radius.at(0.25), 8.0);
    assert_eq!(radius.at(1.0), 8.0);
    assert_eq!(radius.at(4.0), 8.0);
}

#[test]
fn a_scaled_hit_radius_grows_with_zoom_down_to_a_floor() {
    let radius = HitRadius::Scaled {
        base: 9.0,
        min_zoom: 0.6,
    };
    assert_eq!(radius.at(1.0), 9.0);
    assert_eq!(radius.at(2.0), 18.0);
    assert_eq!(radius.at(0.6), 5.4);
    assert_eq!(radius.at(0.2), 5.4);
}

#[test]
fn wire_widths_are_fixed_or_scaled_with_a_floor() {
    let fixed_width = WireWidth::Fixed(1.5);
    assert_eq!(fixed_width.at(0.25), 1.5);
    assert_eq!(fixed_width.at(1.0), 1.5);
    assert_eq!(fixed_width.at(4.0), 1.5);

    let scaled_width = WireWidth::Scaled {
        base: 2.0,
        min: 1.0,
    };
    assert_eq!(scaled_width.at(2.0), 4.0);
    assert_eq!(scaled_width.at(0.25), 1.0);
}

#[test]
fn clamped_text_is_capped_and_held_at_its_minimum() {
    let text_size = TextSize {
        size: 11.0,
        min: 6.0,
        max: 16.0,
        small: SmallText::Clamp,
    };
    assert_eq!(text_size.at(1.0), Some(11.0));
    assert_eq!(text_size.at(2.0), Some(16.0));
    assert_eq!(text_size.at(0.25), Some(6.0));
}

#[test]
fn hidden_text_disappears_below_its_minimum() {
    let text_size = TextSize {
        size: 11.0,
        min: 6.0,
        max: 16.0,
        small: SmallText::Hide,
    };
    assert_eq!(text_size.at(0.25), None);
    assert_eq!(text_size.at(1.0), Some(11.0));
    assert_eq!(text_size.at(0.5), None);
}

#[test]
fn zoom_limits_clamp_both_ways() {
    let limits = ZoomLimits { min: 0.1, max: 3.0 };
    assert_eq!(limits.clamp(0.01), 0.1);
    assert_eq!(limits.clamp(100.0), 3.0);
    assert_eq!(limits.clamp(1.5), 1.5);
}
