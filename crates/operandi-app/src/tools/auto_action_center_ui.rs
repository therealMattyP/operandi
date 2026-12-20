//! The Automatic Action Center's own rows in the live tool's panel (spec
//! ac-axis-fields-2026-12-12, AAX-01/02/14; issue #1166).
//!
//! With the Automatic centre rule (C-AUTO, `CenterMode::Automatic`) a
//! transform tool's Tool Properties gets an "Auto Action Center" section:
//! Center X / Y / Z in scene units. Typing a value moves the action centre
//! there at once (`SetActionCenter`, the same placement a viewport click
//! makes); the geometry doesn't move. These are the centre's own position,
//! separate from the tool's offset rows (AAX-02). (none) shares the centre
//! rule but has no section (AAX-01).
//!
//! With Automatic's axis rule (A-AUTO: Automatic, Selection Center Auto
//! Axis) an "Action Axis Auto" section follows: X / Y / Z buttons for the
//! main axis (one lit; none once the handle has turned the frame, AAX-10)
//! and the Handle dropdown (None, Single Handle, Two Handles; AAX-06).
//! A button puts the frame back on Automatic's own axes (AAX-09). None of
//! it is an undo step (AAX-15, Jason 2026-12-12): tool context, like
//! the Action Center choice itself (UIC-225 class: UI).
//!
//! Provisional (spec open questions): the rows show the centre in force,
//! so they follow a viewport click too (AAX-13 says the reference leaves
//! them stale; AAX-Q7). Deform Space (AAX-01, AAX-Q4) is left out until
//! its meaning is known (UIC-117: no row with nothing behind it).
use crate::form::Unit;
use crate::live_fields::LiveP;
use crate::tool_form::{self as tf, Item, ToolForm};
use crate::*;
use operandi_core::CenterMode;
use operandi_core::auto_axis::AxisHandle;

/// The section's title (AAX-01).
pub(crate) const SECTION: &str = "Auto Action Center";
/// The centre rows' key; the rows are `operandi.center0`..`2`, the keys
/// Bend's own centre rows use.
pub(crate) const CENTER_KEY: &str = "operandi.center";
/// The axis section's title (AAX-01), as Bend's.
pub(crate) const AXIS_SECTION: &str = "Action Axis Auto";
/// The X / Y / Z buttons' key, as Bend's.
pub(crate) const AXIS_KEY: &str = "operandi.actionAxis";
/// The Handle dropdown's key.
pub(crate) const HANDLE_KEY: &str = "operandi.axisHandle";

impl Operandi {
    /// Whether the live panel shows the Automatic centre rows: Automatic's
    /// centre rule (not (none), AAX-01), a tool with an action centre to
    /// move, in the 3D view. Bend draws its own centre rows (BN-02).
    pub(crate) fn shows_auto_centre(&self, live: &Live) -> bool {
        self.editor.action_context.center == CenterMode::Automatic
            && live.action_frame.is_some()
            && live.params.uv.is_none()
            && live.tool != Tool::Bend
    }

    /// Adds the "Auto Action Center" section to the live panel `f` when
    /// it applies (`shows_auto_centre`).
    pub(crate) fn auto_action_center_rows(&self, live: &Live, f: &mut ToolForm<LiveP>) {
        if !self.shows_auto_centre(live) {
            return;
        }
        let rows: Vec<Item<LiveP>> = tf::vector(
            CENTER_KEY,
            "Center",
            Unit::Distance,
            |p: &LiveP| p.centre.unwrap_or_default(),
            |p, axis, v| {
                let mut at = p.centre.ok_or("This tool has no center to move")?;
                at[axis] = v;
                p.centre = Some(at);
                Ok(())
            },
        )
        .into_iter()
        .map(|field| {
            Item::Field(Box::new(
                field
                    .tip("Where the action centre sits; typing moves it there (the geometry stays put)")
                    // AAX-14: the centre moves straight away, through the
                    // same command a viewport click uses.
                    .command(|app, p| {
                        if let Some(at) = p.centre {
                            app.run(Command::SetActionCenter(at));
                        }
                    }),
            ))
        })
        .collect();
        f.section(SECTION, false, rows);
    }

    /// Whether the live panel shows the Action Axis rows: Automatic's
    /// axis rule, a tool with an action frame, in the 3D view. Bend has
    /// its own axis row (BN-03).
    pub(crate) fn shows_action_axis(&self, live: &Live) -> bool {
        self.editor.has_action_axis()
            && live.action_frame.is_some()
            && live.params.uv.is_none()
            && live.tool != Tool::Bend
    }

    /// Adds the "Action Axis Auto" section (AAX-01/05/06/09).
    pub(crate) fn action_axis_rows(&self, live: &Live, f: &mut ToolForm<LiveP>) {
        if !self.shows_action_axis(live) {
            return;
        }
        // UIC-89: joined segments, one lit (none after a free turn).
        let axis = tf::segments(
            AXIS_KEY,
            "Axis",
            &[(Some(0u8), "X"), (Some(1), "Y"), (Some(2), "Z")],
            |p: &LiveP| p.auto_axis.lit(),
            |p, axis| {
                if let Some(axis) = axis {
                    p.auto_axis.main = axis;
                }
            },
        )
        .tip("The main axis; a click also puts the axes back square to the world")
        .command(|app, p| {
            app.run(Command::SetActionAxis(p.auto_axis.main));
        });
        // UIC-88/113: a dropdown.
        let handle = tf::choice(
            HANDLE_KEY,
            "Handle",
            &AxisHandle::LIST,
            |p: &LiveP| p.auto_axis.handle,
            |p, handle| p.auto_axis.handle = handle,
        )
        .tip("Show a handle that turns the axes: Single turns them freely, Two spins them about the main axis")
        .command(|app, p| {
            app.run(Command::ActionAxisHandle(p.auto_axis.handle));
        });
        f.section(
            AXIS_SECTION,
            false,
            vec![Item::Field(Box::new(axis)), Item::Field(Box::new(handle))],
        );
    }
}
