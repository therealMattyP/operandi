//! A-AUTO's Action Axis: the X / Y / Z main-axis choice, the axis handle
//! setting and the frame the handle turns (spec ac-axis-fields-2026-12-12,
//! AAX-05..12 and 15..18; AC rule sheet v8 row A-AUTO; issue #1166).
//!
//! The state is tool context, not scene data: it is not an undo step
//! (AAX-15, Jason 2026-12-12), it outlives dropping and picking the tool
//! again (AAX-16), carries over between Automatic and Selection Center
//! Auto Axis (AAX-07), and goes back to the default (world axes, main
//! axis X, no handle) when another axis rule is chosen (AAX-18).
//!
//! Every transform tool reads the turned frame through the pivot service
//! (`PivotRequest::turn`), so its handle, typed values and drags agree
//! (sheet section 7).
use crate::{AxisRule, PickedFrame, Result};
use glam::{DMat3, DQuat, DVec3};

/// The Handle dropdown (AAX-06), in its order.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum AxisHandle {
    /// No handle: only the tool's own gizmo.
    #[default]
    None,
    /// One line along the negative main axis; dragging its square turns
    /// the whole frame freely (AAX-10).
    Single,
    /// Two lines along the other two axes; dragging a square spins the
    /// frame about the main axis only (AAX-11).
    Two,
}

impl AxisHandle {
    /// The dropdown's entries, in order (AAX-06).
    pub const LIST: [(Self, &'static str); 3] = [
        (Self::None, "None"),
        (Self::Single, "Single Handle"),
        (Self::Two, "Two Handles"),
    ];
}

/// Automatic's Action Axis setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct AutoAxis {
    /// The main axis, 0 X, 1 Y, 2 Z. X by default (AAX-Q3, provisional).
    pub main: u8,
    /// The frame the handle turned, `None` for the plain Automatic axes
    /// (the World's, or a fixed upright work plane's).
    pub turn: Option<PickedFrame>,
    pub handle: AxisHandle,
}

impl AutoAxis {
    /// The X / Y / Z button that is lit: the main axis, none once the
    /// handle has turned the frame (AAX-10).
    pub fn lit(self) -> Option<u8> {
        self.turn.is_none().then_some(self.main)
    }
    /// The world directions the handle's lines point along from the
    /// centre, in frame `basis`, each paired with the axis it stands for:
    /// Single, the negative main axis; Two, the two other axes (main Z:
    /// +X and +Y; AAX-08).
    pub fn handle_lines(self, basis: DMat3) -> Vec<(usize, DVec3)> {
        let main = usize::from(self.main.min(2));
        match self.handle {
            AxisHandle::None => Vec::new(),
            AxisHandle::Single => vec![(main, -basis.col(main))],
            AxisHandle::Two => (0..3)
                .filter(|a| *a != main)
                .map(|a| (a, basis.col(a)))
                .collect(),
        }
    }
}

/// AAX-10: `basis` turned so its main axis points from a square at
/// `toward` (a direction from the centre) through the centre, the other
/// two following by the shortest turn. `None` for a zero direction.
pub fn turn_main(basis: DMat3, main: usize, toward: DVec3) -> Option<DMat3> {
    let want = (-toward).try_normalize()?;
    let have = basis.col(main).try_normalize()?;
    Some(orthonormal(
        DMat3::from_quat(DQuat::from_rotation_arc(have, want)) * basis,
    ))
}

/// AAX-11: `basis` spun about its main axis so axis `axis` points at
/// `toward` (made square to the main axis). `None` when `toward` runs
/// along the main axis.
pub fn spin_about_main(basis: DMat3, main: usize, axis: usize, toward: DVec3) -> Option<DMat3> {
    let m = basis.col(main).try_normalize()?;
    let want = (toward - m * toward.dot(m)).try_normalize()?;
    let have = basis.col(axis).try_normalize()?;
    let angle = have.cross(want).dot(m).atan2(have.dot(want));
    Some(orthonormal(
        DMat3::from_quat(DQuat::from_axis_angle(m, angle)) * basis,
    ))
}

/// The nearest right-handed square frame to `b` (keeps X, then Y).
fn orthonormal(b: DMat3) -> DMat3 {
    let x = b.x_axis.normalize();
    let z = x.cross(b.y_axis).normalize();
    let y = z.cross(x);
    DMat3::from_cols(x, y, z)
}

impl crate::Editor {
    /// Whether the Action Axis rows and handle apply: Automatic's axis rule
    /// (Automatic, Selection Center Auto Axis; not (none), AAX-01).
    pub fn has_action_axis(&self) -> bool {
        self.action_context.axis_rule() == Some(AxisRule::Auto)
    }
    /// The turned frame the pivot service uses in place of Automatic's
    /// axes, if the handle has turned it.
    pub fn auto_axis_turn(&self) -> Option<DMat3> {
        self.has_action_axis()
            .then_some(self.auto_axis.turn)
            .flatten()
            .map(PickedFrame::basis)
    }
    /// `Command::SetActionAxis`: an X / Y / Z button. The frame goes back
    /// to Automatic's own axes with `main` as the main axis (AAX-09).
    pub(crate) fn set_action_axis(&mut self, main: u8) -> Result<()> {
        if main > 2 {
            return Err("The action axis must be 0 (X), 1 (Y) or 2 (Z)".into());
        }
        self.require_action_axis()?;
        self.auto_axis.main = main;
        self.auto_axis.turn = None;
        self.refresh_live_axes()
    }
    /// `Command::ActionAxisHandle`: the Handle dropdown (AAX-06).
    pub(crate) fn set_action_axis_handle(&mut self, handle: AxisHandle) -> Result<()> {
        self.require_action_axis()?;
        self.auto_axis.handle = handle;
        Ok(())
    }
    /// `Command::TurnActionAxis`: the frame the axis handle turned to
    /// (AAX-10/11). Not an undo step (AAX-15).
    pub(crate) fn turn_action_axis(&mut self, frame: PickedFrame) -> Result<()> {
        self.require_action_axis()?;
        let basis = frame.basis();
        if !basis.is_finite() || (basis.determinant() - 1.).abs() > 1e-6 {
            return Err("The turned axes must be a square, right-handed frame".into());
        }
        self.auto_axis.turn = Some(frame);
        self.refresh_live_axes()
    }
    /// AAX-18: another axis rule puts the Action Axis back to its default.
    /// Called once the new Action Center is in force.
    pub(crate) fn follow_action_axis(&mut self) {
        if !self.has_action_axis() {
            self.auto_axis = AutoAxis::default();
        }
    }
    fn require_action_axis(&self) -> Result<()> {
        if self.has_action_axis() {
            Ok(())
        } else {
            Err("Only Automatic axes have an Action Axis".into())
        }
    }
    /// The live tool's handle takes the new axes, its centre kept; a tool
    /// that has already moved something re-applies its values in the new
    /// frame (sheet section 7).
    fn refresh_live_axes(&mut self) -> Result<()> {
        let Some(live) = &self.session.live else {
            return Ok(());
        };
        let Some(frame) = live.action_frame else {
            return Ok(());
        };
        let basis = match self.auto_axis_turn() {
            Some(turn) => turn,
            None => crate::AxisOrientation::World.basis_in(&live.base)?,
        };
        let applied = live.applied.then(|| live.params.clone());
        if let Some(live) = &mut self.session.live {
            live.action_frame = Some(crate::ActionFrame {
                center: frame.center,
                basis,
            });
        }
        if let Some(parameters) = applied {
            self.preview(parameters, false)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: DVec3, b: DVec3) -> bool {
        (a - b).length() < 1e-9
    }

    #[test]
    fn single_handle_points_the_main_axis_away_from_the_square() {
        // Main axis Y; the square dragged to +X: Y now runs along -X.
        let b = turn_main(DMat3::IDENTITY, 1, DVec3::X).unwrap();
        assert!(close(b.y_axis, -DVec3::X));
        // Z, square to the turn, stays put (shortest turn).
        assert!(close(b.z_axis, DVec3::Z));
        assert!((b.determinant() - 1.).abs() < 1e-9);
    }

    #[test]
    fn two_handles_spin_only_about_the_main_axis() {
        // Main axis Z; drag X's square toward (1, 1, 5): X turns to 45°
        // in the XY plane and Z stays.
        let b = spin_about_main(DMat3::IDENTITY, 2, 0, DVec3::new(1., 1., 5.)).unwrap();
        assert!(close(b.z_axis, DVec3::Z));
        assert!(close(b.x_axis, DVec3::new(1., 1., 0.).normalize()));
        assert!(spin_about_main(DMat3::IDENTITY, 2, 0, DVec3::Z).is_none());
    }

    #[test]
    fn handle_lines_follow_the_setting() {
        let mut a = AutoAxis {
            main: 2,
            ..AutoAxis::default()
        };
        assert!(a.handle_lines(DMat3::IDENTITY).is_empty());
        a.handle = AxisHandle::Single;
        assert_eq!(a.handle_lines(DMat3::IDENTITY), vec![(2, -DVec3::Z)]);
        a.handle = AxisHandle::Two;
        assert_eq!(
            a.handle_lines(DMat3::IDENTITY),
            vec![(0, DVec3::X), (1, DVec3::Y)]
        );
        // Lit button: none once turned.
        assert_eq!(a.lit(), Some(2));
        a.turn = Some(PickedFrame::WORLD);
        assert_eq!(a.lit(), None);
    }
}
