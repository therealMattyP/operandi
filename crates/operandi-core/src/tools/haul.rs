//! The shared drag layer, "drag controls" in the UI and "hauls" here
//! (specifications/loop-slice-2026-11-15/BEHAVIOR-DRAG-LAYER.md, BIBLE
//! UIC-76): a drag away from every handle changes one of the live tool's
//! values, picked by mouse button and direction.
//!
//! Two parts, both without a window:
//!
//! - [`table`]: which value each button drives per tool, read from
//!   `presets/factory-hauls.toml` (data, so the user can edit it later:
//!   DL-08). A value is the key of a Tool Properties field; the app changes
//!   it through that field, the same route as typing.
//! - [`Tracker`]: one drag's bookkeeping in screen pixels (DL-02): the axis
//!   lock (DL-04), whole-number stepping (DL-05) and the sign (DL-06).
//!
//! The layer sits in the tool chain after action centre, falloff, symmetry
//! and snapping, and after the tool's handles get first pick (DL-01). Where
//! the app checks for it is in `operandi-app/src/viewport/haul_view.rs`.
use crate::Tool;
use serde::{Deserialize, Serialize};
use std::sync::OnceLock;

pub mod overrides;
pub mod saved;

/// Provisional feel numbers, all in one place. Jason hasn't tried them at
/// the mouse yet (QUESTIONS.md section C).
pub mod feel {
    /// DL-Q01 (provisional): the first this many pixels of motion pick the
    /// drag's axis; until then nothing changes.
    pub const AXIS_LOCK_PX: f32 = 4.;
    /// DT-04 (measured, drag-tool parity v0.1; answers DL-Q02): a
    /// whole-number value (count, sides, segments) changes by one per this
    /// many pixels of right drag, the first step at 20 px.
    pub const WHOLE_STEP_PX: f32 = 20.;
    /// LS-Q02 (provisional): Loop Slice's left drag moves the current slice
    /// one slider-bar pixel per screen pixel, the same feel as dragging its
    /// triangle on the bar.
    pub const LOOP_SLICE_BAR_PX_PER_PX: f64 = 1.;
    /// Smooth values with no view scale: change per pixel. Distances
    /// follow the view instead (metres under one pixel at the selection,
    /// like the handle drags).
    pub const PERCENT_PER_PX: f64 = 0.5;
    /// DT-05 (measured): Edge Bevel's middle-drag Depth goes 100 % to
    /// 132 % over a 100 px drag.
    pub const DEPTH_PERCENT_PER_PX: f64 = 0.32;
    pub const DEGREES_PER_PX: f64 = 0.5;
    pub const SCALAR_PER_PX: f64 = 0.01;
}

const FACTORY_TOML: &str = include_str!("../../presets/factory-hauls.toml");

/// A mouse button the layer can claim.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Button {
    Left,
    Middle,
    Right,
}

/// Which screen direction drives a value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    /// Left/right; right is more.
    Sideways,
    /// Up/down; up is more.
    Up,
}

/// One mouse button and direction: what a channel's Haul column cell holds
/// (Channel Haul, CHL-181..184; `Animation::hauls`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub button: Button,
    pub axis: Axis,
}
impl Slot {
    /// CHL-181: what a selected channel with no assignment of its own
    /// hauls with, the left button sideways.
    pub const IMPLICIT: Slot = Slot {
        button: Button::Left,
        axis: Axis::Sideways,
    };
}

/// What one button drives in each direction (field keys). A direction may
/// drive several values together (a Cube step's three sizes, MSH-03); an
/// empty list drives nothing. In the table one value may be a plain name.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Pair {
    #[serde(default, deserialize_with = "one_or_more")]
    pub sideways: Vec<String>,
    #[serde(default, deserialize_with = "one_or_more")]
    pub up: Vec<String>,
}
impl Pair {
    pub fn get(&self, axis: Axis) -> &[String] {
        match axis {
            Axis::Sideways => &self.sideways,
            Axis::Up => &self.up,
        }
    }
    fn is_empty(&self) -> bool {
        self.sideways.is_empty() && self.up.is_empty()
    }
}

/// `"sides"` or `["sizeX", "sizeY"]`.
fn one_or_more<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<String>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Names {
        One(String),
        More(Vec<String>),
    }
    Ok(match Names::deserialize(d)? {
        Names::One(name) => vec![name],
        Names::More(names) => names,
    })
}

/// One tool's row of the table.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Row {
    /// The editor tool, by its enum name.
    pub tool: String,
    #[serde(default)]
    pub left: Pair,
    #[serde(default)]
    pub middle: Pair,
    #[serde(default)]
    pub right: Pair,
}
impl Row {
    pub fn pair(&self, button: Button) -> &Pair {
        match button {
            Button::Left => &self.left,
            Button::Middle => &self.middle,
            Button::Right => &self.right,
        }
    }
    /// DL-09: the layer claims only buttons with at least one value.
    pub fn claims(&self, button: Button) -> bool {
        !self.pair(button).is_empty()
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    tool: Vec<Row>,
    /// Create tools that run as their own numeric session rather than as
    /// an editor [`Tool`] (GitHub #13); `tool` names the [`Session`].
    #[serde(default)]
    session: Vec<Row>,
    /// Mesh Stack ops (GitHub #26, #2914): `tool` is the op type
    /// (`prim.cylinder.item`) and the values are the op's own value names
    /// (a deformer's: its effector item's settings).
    #[serde(default)]
    meshop: Vec<Row>,
}

/// The numeric create sessions the layer can drive (GitHub #13): tools
/// whose Tool Properties belong to their own session, not to an editor
/// [`Tool`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Session {
    Arc,
    Capsule,
    Cone,
    Ellipsoid,
    /// The Spiral curve tool, once it has a spiral.
    Spiral,
    Torus,
    Tube,
}
impl Session {
    pub const ALL: [Self; 7] = [
        Self::Arc,
        Self::Capsule,
        Self::Cone,
        Self::Ellipsoid,
        Self::Spiral,
        Self::Torus,
        Self::Tube,
    ];
}

/// Every tool's row, parsed from TOML text; refuses unknown tools and a
/// tool listed twice.
pub fn parse(text: &str) -> std::result::Result<Vec<(Tool, Row)>, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut rows: Vec<(Tool, Row)> = Vec::new();
    for row in file.tool {
        let Some(tool) = Tool::ALL.into_iter().find(|t| format!("{t:?}") == row.tool) else {
            return Err(format!("hauls: unknown tool {}", row.tool));
        };
        if rows.iter().any(|(t, _)| *t == tool) {
            return Err(format!("hauls: {} is listed twice", row.tool));
        }
        rows.push((tool, row));
    }
    Ok(rows)
}

/// Every session's row from TOML text; refuses unknown sessions and a
/// session listed twice.
pub fn parse_sessions(text: &str) -> std::result::Result<Vec<(Session, Row)>, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut rows: Vec<(Session, Row)> = Vec::new();
    for row in file.session {
        let Some(session) = Session::ALL
            .into_iter()
            .find(|s| format!("{s:?}") == row.tool)
        else {
            return Err(format!("hauls: unknown session {}", row.tool));
        };
        if rows.iter().any(|(s, _)| *s == session) {
            return Err(format!("hauls: {} is listed twice", row.tool));
        }
        rows.push((session, row));
    }
    Ok(rows)
}

/// The factory session rows, read once.
pub fn session_table() -> &'static [(Session, Row)] {
    static ROWS: OnceLock<Vec<(Session, Row)>> = OnceLock::new();
    ROWS.get_or_init(|| parse_sessions(FACTORY_TOML).expect("presets/factory-hauls.toml"))
}

/// `session`'s row, if the table has one.
pub fn session_row(session: Session) -> Option<&'static Row> {
    session_table()
        .iter()
        .find(|(s, _)| *s == session)
        .map(|(_, r)| r)
}

/// Every Mesh Stack op row from TOML text, by op type; refuses an op
/// listed twice. That each type and value exists is checked in
/// `mesh_stack_tests`, which knows the op table.
pub fn parse_meshops(text: &str) -> std::result::Result<Vec<Row>, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let mut rows: Vec<Row> = Vec::new();
    for row in file.meshop {
        if rows.iter().any(|r| r.tool == row.tool) {
            return Err(format!("hauls: {} is listed twice", row.tool));
        }
        rows.push(row);
    }
    Ok(rows)
}

/// The factory Mesh Stack op rows, read once.
pub fn meshop_table() -> &'static [Row] {
    static ROWS: OnceLock<Vec<Row>> = OnceLock::new();
    ROWS.get_or_init(|| parse_meshops(FACTORY_TOML).expect("presets/factory-hauls.toml"))
}

/// The row for Mesh Stack op type `type_id` (`prim.cylinder.item`), if
/// the table has one (GitHub #26).
pub fn meshop_row(type_id: &str) -> Option<&'static Row> {
    meshop_table().iter().find(|r| r.tool == type_id)
}

/// The factory table, read once.
pub fn table() -> &'static [(Tool, Row)] {
    static ROWS: OnceLock<Vec<(Tool, Row)>> = OnceLock::new();
    ROWS.get_or_init(|| parse(FACTORY_TOML).expect("presets/factory-hauls.toml"))
}

/// `tool`'s row, if the table has one.
pub fn row(tool: Tool) -> Option<&'static Row> {
    if let Tool::Kit(tool) = tool {
        return tool.info().haul.as_ref();
    }
    table().iter().find(|(t, _)| *t == tool).map(|(_, r)| r)
}

/// Whether a drag with `button` belongs to the layer while `tool` is live
/// (DL-09: otherwise it falls through to the tool's own drag).
pub fn claims(tool: Tool, button: Button) -> bool {
    row(tool).is_some_and(|r| r.claims(button))
}

/// How a value changes with distance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rate {
    /// Whole numbers: one step per `feel::WHOLE_STEP_PX` (DL-05).
    Whole,
    /// Smooth values: this much per pixel.
    PerPixel(f64),
}

/// The user's drag feel (DF-01..DF-04, Jason 2026-12-14, approved
/// departure): the ONE place every viewport drag that changes numbers
/// (hauls, Channel Haul, a tool's drag off its handles, numeric drags)
/// turns pointer travel into value travel, so they all feel the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feel {
    /// DF-01: up/down travel counts this many times (forward/back mouse
    /// motion is harder than left/right).
    pub vertical_gain: f32,
    /// DF-02: on a two-value drag, the other direction is ignored this
    /// many pixels near the press...
    pub slip_px: f32,
    /// ... and while the pointer stays within this many degrees of the
    /// main direction, so the allowance grows with a long drag.
    pub slip_deg: f32,
}

impl Feel {
    /// No boost and no slip tolerance: pointer travel as it is.
    pub const EVEN: Self = Self {
        vertical_gain: 1.,
        slip_px: 0.,
        slip_deg: 0.,
    };

    /// Screen travel `d` from the press (x right, y DOWN) as value travel
    /// (same axes). `main` is the drag's main direction, decided once the
    /// pointer leaves the `AXIS_LOCK_PX` click zone and kept for the drag.
    /// `None` while still inside it (DF-03: nothing moves yet, so the
    /// first pixels can't nudge the other value). With `two_values` the
    /// other direction gets the slip tolerance (DF-02), easing in from its
    /// edge with no jump; up/down always gets the boost (DF-01).
    pub fn travel(
        &self,
        d: [f32; 2],
        two_values: bool,
        main: &mut Option<Axis>,
    ) -> Option<[f32; 2]> {
        let [mut x, mut y] = d;
        if main.is_none() && x.abs().max(y.abs()) >= feel::AXIS_LOCK_PX {
            *main = Some(if x.abs() >= y.abs() {
                Axis::Sideways
            } else {
                Axis::Up
            });
        }
        let main = (*main)?;
        if two_values {
            let cone = self.slip_deg.clamp(0., 89.).to_radians().tan();
            let ease = |minor: f32, major: f32| {
                let allowance = self.slip_px.max(major.abs() * cone);
                minor.signum() * (minor.abs() - allowance).max(0.)
            };
            match main {
                Axis::Sideways => y = ease(y, x),
                Axis::Up => x = ease(x, y),
            }
        }
        Some([x, y * self.vertical_gain])
    }
}

/// One haul in progress: where it started, and once the motion is clear,
/// which axis it is locked to (DL-04).
#[derive(Clone, Debug, PartialEq)]
pub struct Tracker {
    pub start: [f32; 2],
    pub axis: Option<Axis>,
    /// The pointer has left the dead zone once (a click never does).
    pub dragging: bool,
    /// Which axes have a value; a button with one value locks to it at once.
    sideways: bool,
    up: bool,
}

impl Tracker {
    /// A haul of `pair` starting at screen point `start` (y grows down).
    pub fn new(start: [f32; 2], pair: &Pair) -> Self {
        let (sideways, up) = (!pair.sideways.is_empty(), !pair.up.is_empty());
        Self {
            start,
            // Provisional (DL-B01): a button with a single value takes any
            // motion for it, so a drag that starts a little crooked still
            // works. With two values the first clear direction wins.
            axis: match (sideways, up) {
                (true, false) => Some(Axis::Sideways),
                (false, true) => Some(Axis::Up),
                _ => None,
            },
            dragging: false,
            sideways,
            up,
        }
    }

    /// Whether the pointer has moved far enough to count as a drag rather
    /// than a click.
    pub fn moved(&self, at: [f32; 2]) -> bool {
        let (dx, dy) = (at[0] - self.start[0], at[1] - self.start[1]);
        dx.abs().max(dy.abs()) >= feel::AXIS_LOCK_PX
    }

    /// The pointer is at `at`: the locked axis and the signed distance
    /// along it from the press (right and up positive), or `None` while
    /// the pointer is still inside the dead zone. The lock is decided once
    /// and kept for the drag. Up/down distance gets `feel`'s boost
    /// (DF-01); a haul drives one direction only, so slip doesn't apply.
    pub fn update(&mut self, at: [f32; 2], feel: &Feel) -> Option<(Axis, f32)> {
        let (dx, dy) = (at[0] - self.start[0], -(at[1] - self.start[1]));
        self.dragging |= self.moved(at);
        if !self.dragging {
            return None;
        }
        if self.axis.is_none() {
            self.axis = Some(if dx.abs() >= dy.abs() {
                Axis::Sideways
            } else {
                Axis::Up
            });
        }
        let axis = self.axis?;
        let has = match axis {
            Axis::Sideways => self.sideways,
            Axis::Up => self.up,
        };
        has.then_some((
            axis,
            match axis {
                Axis::Sideways => dx,
                Axis::Up => dy * feel.vertical_gain,
            },
        ))
    }
}

/// The change for `distance` signed pixels at `rate`: whole steps count
/// only full steps (toward zero), smooth values scale.
pub fn change(distance: f32, rate: Rate) -> f64 {
    match rate {
        Rate::Whole => (distance / feel::WHOLE_STEP_PX).trunc() as f64,
        Rate::PerPixel(per) => f64::from(distance) * per,
    }
}
