//! Two pure helpers of the rig Schematic that One Schematic step 4 must
//! keep byte for byte: `place_arg` writes the place list of every
//! `schematicPlace` / `workspaceAdd` line, and `wire_distance` decides
//! which wire a click picks (within 6 points).
use super::schematic_ui::place_arg;
use crate::node_canvas::geometry::wire_distance_to_samples as wire_distance;
use eframe::egui::{Pos2, pos2};

/// A straight wire from (0, 0) to (160, 0), its handles on the line.
fn straight() -> [Pos2; 4] {
    [pos2(0., 0.), pos2(40., 0.), pos2(120., 0.), pos2(160., 0.)]
}

/// One place, written as the Schematic writes it.
fn one(key: &str, at: [f32; 2]) -> String {
    let key = key.to_string();
    place_arg([(&key, &at)])
}

#[test]
fn a_point_on_a_straight_wire_is_zero_away_and_one_place_is_braced() {
    assert_eq!(wire_distance(straight(), pos2(0., 0.)), 0.);
    assert_eq!(one("piece:4", [326., 35.]), "{piece:4@326/35}");
}

#[test]
fn a_point_5_above_the_straight_wire_s_start_is_5_away() {
    assert_eq!(wire_distance(straight(), pos2(0., -5.)), 5.0);
}

#[test]
fn the_wire_s_end_point_160_0_is_0_away() {
    assert_eq!(wire_distance(straight(), pos2(160., 0.)), 0.);
}

#[test]
fn a_point_10_beyond_the_end_is_10_away() {
    assert_eq!(wire_distance(straight(), pos2(170., 0.)), 10.);
}

#[test]
fn a_point_far_off_is_more_than_6_away() {
    assert!(wire_distance(straight(), pos2(80., 100.)) > 6.);
}

#[test]
fn place_arg_rounds_halves_away_from_zero() {
    assert_eq!(one("n", [2.5, -2.5]), "{n@3/-3}");
}

#[test]
fn place_arg_rounds_other_fractions_to_the_nearest() {
    assert_eq!(one("n", [10.4, 10.6]), "{n@10/11}");
}

#[test]
fn a_small_negative_value_rounds_to_negative_zero_and_is_written_minus_zero() {
    assert_eq!(one("n", [-0.4, 0.]), "{n@-0/0}");
}

#[test]
fn two_places_keep_the_order_they_are_given_joined_by_a_comma_with_no_space() {
    let places = [
        ("item:1".to_string(), [-51., 0.]),
        ("piece:4".to_string(), [294., 0.]),
    ];
    assert_eq!(
        place_arg(places.iter().map(|(k, p)| (k, p))),
        "{item:1@-51/0,piece:4@294/0}"
    );
}

#[test]
fn no_places_writes_empty_braces() {
    assert_eq!(
        place_arg(Vec::<(String, [f32; 2])>::new().iter().map(|(k, p)| (k, p))),
        "{}"
    );
}
