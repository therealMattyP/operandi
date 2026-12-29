//! Room after a node that grew, on a material graph (NG-311d).
use super::*;
use eframe::egui::{pos2, vec2};

/// Where nodes at these places, of these sizes and first widths, are drawn.
fn drawn(nodes: &[(Pos2, Vec2, f32)]) -> Vec<Pos2> {
    let at: Vec<_> = nodes.iter().map(|n| Some(n.0)).collect();
    let sizes: Vec<_> = nodes.iter().map(|n| n.1).collect();
    let was: Vec<_> = nodes.iter().map(|n| n.2).collect();
    let by = shifts(&at, &sizes, &was);
    let moved = nodes.iter().zip(by).map(|(n, by)| n.0 + vec2(by, 0.));
    moved.collect()
}

const SMALL: Vec2 = vec2(176., 66.);

#[test]
fn nodes_put_close_or_over_each_other_stay() {
    let nodes = [
        (pos2(0., 0.), vec2(285., 170.), 285.),
        (pos2(200., 20.), SMALL, 176.),
        (pos2(290., 0.), SMALL, 176.),
        (pos2(10., 60.), vec2(176., 300.), 176.),
    ];
    assert_eq!(drawn(&nodes), nodes.map(|n| n.0));
}

/// Sylvain, 2026-12-28: a widened Surface nearly touched the output.
#[test]
fn a_node_grown_wide_moves_the_next_and_whats_after_it() {
    let at = drawn(&[
        (pos2(0., 0.), vec2(285., 170.), 176.),
        (pos2(220., 0.), SMALL, 176.),
        (pos2(220., 400.), SMALL, 176.),
        (pos2(440., 400.), SMALL, 176.),
        (pos2(0., 400.), SMALL, 176.),
    ]);
    assert_eq!(at[1].x, 285. + ROOM);
    assert_eq!(at[2].x, at[1].x);
    assert_eq!(at[3].x - at[2].x, 220.);
    assert_eq!(at[4], pos2(0., 400.));
}

#[test]
fn a_growing_node_keeps_a_smaller_room_people_chose() {
    let at = drawn(&[
        (pos2(0., 0.), vec2(236., 66.), 176.),
        (pos2(181., 0.), SMALL, 176.),
    ]);
    assert_eq!(at[1].x, 236. + 5.);
}

#[test]
fn a_node_with_room_to_grow_into_moves_nothing() {
    let nodes = [
        (pos2(0., 0.), vec2(285., 66.), 176.),
        (pos2(400., 0.), SMALL, 176.),
        // Under it, not beside it.
        (pos2(250., 80.), SMALL, 176.),
    ];
    assert_eq!(drawn(&nodes), nodes.map(|n| n.0));
}
