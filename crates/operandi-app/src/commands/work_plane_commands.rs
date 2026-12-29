//! The work plane's command lines and key actions (Work Plane spec
//! WP-29..33, WP-71). The handlers live in `viewport/work_plane_moves.rs`
//! as `Operandi` methods; registering them here keeps the commands area
//! from naming the viewport area (docs/AREA_DEPENDENCIES.md).
use crate::command_handlers::{Commands, on, on_words};
use crate::*;
use operandi_core::command_runtime::CommandState;

/// Each work plane command line and what it runs.
pub(crate) fn register(r: &mut Commands) {
    on(r, &["operandi.workPlane.alignToGeometry"], |a, _| {
        a.align_workplane_to_geometry()
    });
    on(r, &["operandi.workPlane.alignToView"], |a, _| {
        a.align_workplane_to_view()
    });
    on_words(r, &["operandi.workPlane.alignToScreen"], |a, c| {
        a.align_to_screen_command(c.rest.trim())
    });
    on(r, &["operandi.workPlane.tool"], |a, _| {
        a.toggle_work_plane_tool()
    });
    r.answer("operandi.workPlane.tool", |a, _| {
        CommandState::lit(a.work_plane_tool_on())
    })
    .unwrap_or_else(|e| panic!("{e}"));
    on(r, &["operandi.workPlane.offsetToSurface"], |a, _| {
        a.offset_workplane_to_surface()
    });
    on_words(r, &["operandi.workPlane.walk"], |a, c| {
        match c.rest.trim() {
            "out" => a.walk_workplane(true),
            "in" => a.walk_workplane(false),
            _ => a.workplane_error("Usage: operandi.workPlane.walk out|in"),
        }
    });
    on_words(
        r,
        &["operandi.workPlane.rotate"],
        |a, c| match axis_and_number(c.rest) {
            None if c.rest.trim().is_empty() => a.open_rotate_work_plane(),
            Some((axis, degrees)) => a.rotate_workplane(axis, degrees),
            None => a.workplane_error("Usage: operandi.workPlane.rotate x|y|z <degrees>"),
        },
    );
    on_words(
        r,
        &["operandi.workPlane.offset"],
        |a, c| match axis_and_number(c.rest) {
            None if c.rest.trim().is_empty() => a.open_offset_work_plane(),
            Some((axis, metres)) => a.offset_workplane(axis, metres),
            None => a.workplane_error("Usage: operandi.workPlane.offset x|y|z <metres>"),
        },
    );
    on_words(r, &["operandi.workPlane.edit"], |a, c| {
        if c.rest.trim().is_empty() {
            a.open_edit_work_plane();
        } else if let Some((center, degrees)) = edit_arguments(c.rest) {
            a.edit_workplane(center, degrees);
        } else {
            a.workplane_error(
                "Usage: operandi.workPlane.edit <cx> <cy> <cz> <rx> <ry> <rz> (metres, degrees)",
            );
        }
    });
    // WP-30's keys: Shift+Page Up / Down turn 90 degrees about X / Z.
    on(r, &["Rotate Work Plane X"], |a, _| {
        a.rotate_workplane(0, QUARTER_TURN)
    });
    on(r, &["Rotate Work Plane Z"], |a, _| {
        a.rotate_workplane(2, QUARTER_TURN)
    });
    on(r, &["Walk Work Plane Out"], |a, _| a.walk_workplane(true));
    on(r, &["Walk Work Plane In"], |a, _| a.walk_workplane(false));
}

/// WP-30: the turn Shift+Page Up / Down make, in degrees.
pub(crate) const QUARTER_TURN: f64 = 90.;

/// "x 90" / "z -2.5": the axis (0 X, 1 Y, 2 Z) and the number.
fn axis_and_number(rest: &str) -> Option<(usize, f64)> {
    let mut words = rest.split_whitespace();
    let axis = match words.next()?.to_ascii_lowercase().as_str() {
        "x" | "0" => 0,
        "y" | "1" => 1,
        "z" | "2" => 2,
        _ => return None,
    };
    let number: f64 = words.next()?.parse().ok()?;
    (words.next().is_none() && number.is_finite()).then_some((axis, number))
}

fn edit_arguments(rest: &str) -> Option<(DVec3, DVec3)> {
    let mut words = rest.split_whitespace();
    let mut values = [0.; 6];
    for value in &mut values {
        *value = words.next()?.parse::<f64>().ok()?;
    }
    let [cx, cy, cz, rx, ry, rz] = values;
    words
        .next()
        .is_none()
        .then_some((DVec3::new(cx, cy, cz), DVec3::new(rx, ry, rz)))
}
