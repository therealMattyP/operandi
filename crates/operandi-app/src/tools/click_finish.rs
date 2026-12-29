//! A click applies a tool that waits for Apply (UIC-78, provisional until
//! the maintainer OKs the wording): a plain left press in empty space in a
//! 3D view (off every handle) does what Apply does, on mouse down for
//! Bridge and Spike (`press_apply_numeric`, #1475) and on a still release
//! for Polygon Reduction. The tool stays live on
//! the result, so changing a value reshapes it (still one undo step) until
//! a new selection or another edit settles it. Drags still drive the tool
//! (DRAG-Q01, UIC-76). When
//! the tool can't apply, nothing changes and the status line says why.
//! Clicks apply while the tool is on (the maintainer, 2026-11-25).
//! With Select Through on, Bridge selects on its working mesh (#1951).
use crate::*;
use input::NumericDrag;

/// How far (in pixels) a press may wander and still count as a click, as
/// Polygon Reduction's stationary click does.
pub(crate) const CLICK_SLOP: f32 = 3.;

impl Operandi {
    /// The release of a plain left click in a 3D view during a numeric
    /// session's press (`drag` is the gesture the press began).
    pub(crate) fn click_finish_numeric(&mut self, drag: &NumericDrag) {
        // A press that applied (`press_apply_numeric`) is done; a click on
        // a live result applies again, as Apply does (settling it).
        if std::mem::take(&mut self.numeric_press_applied) {
            return;
        }
        match drag {
            NumericDrag::Bridge(_) => self.click_apply_bridge(),
            // A press that already changed Strength reshaped the live
            // spike as it dragged; its release isn't a second Apply.
            NumericDrag::Spike(base)
                if self
                    .editor
                    .session
                    .spike
                    .as_ref()
                    .is_some_and(|s| s.requested != *base) => {}
            NumericDrag::Spike(_) => self.click_apply_spike(),
            NumericDrag::Reduction(..) => self.click_apply_reduction(),
            _ => {}
        }
    }

    /// The maintainer's rule (2026-12-15, #1475): a tool that acts on a
    /// click in the viewport acts on mouse DOWN; a toolbar button still
    /// acts on release. So a press in a 3D view applies Bridge or Spike at
    /// once, unless its last result is still live, and the drag that
    /// follows reshapes that result. Before, a drag before the first Apply
    /// changed only the panel and a click that wandered 3 px did nothing,
    /// so Bridge looked dead. Polygon Reduction keeps its press (which
    /// readies the mesh) and its release (which keeps a changed preview).
    pub(crate) fn press_apply_numeric(&mut self) {
        self.numeric_press_applied = false;
        if self.editor.session.bridge.is_some() && !self.editor.bridge_result_live() {
            self.click_apply_bridge();
            self.numeric_press_applied = true;
        } else if self.editor.session.spike.is_some() && !self.editor.spike_result_live() {
            self.click_apply_spike();
            self.numeric_press_applied = true;
        }
    }

    /// Bridge: the press couldn't make a bridge with the segments it
    /// started from (two polygons on one flat strip give a flat one at 0),
    /// so the drag makes it as soon as its segments allow it. Before, the
    /// drag changed only the panel and nothing showed until Apply.
    pub(crate) fn apply_bridge_while_dragging(&mut self) {
        if self.numeric_press_applied && !self.editor.bridge_result_live() {
            self.click_apply_bridge();
        }
    }

    /// Bridge: Apply with the panel's values; the tool stays on.
    fn click_apply_bridge(&mut self) {
        // The panel greys Apply for the same reasons (UIC-92).
        if !self.field_errors.is_empty() {
            self.status = format!("Bridge: {}", crate::unavailable::FIELD_ERRORS);
            return;
        }
        if let Err(e) = self.editor.bridge_eligibility() {
            self.status = format!("Bridge: {e}");
            return;
        }
        if self.run_ok(Command::Apply) {
            self.status = "Bridge applied · change a value to reshape it".into();
        }
    }

    /// Spike: Apply with the panel's Strength; the tool stays on.
    fn click_apply_spike(&mut self) {
        if !self.field_errors.is_empty() {
            self.status = format!("Spike: {}", crate::unavailable::FIELD_ERRORS);
            return;
        }
        if self.run_ok(Command::Apply) {
            self.status = "Spike applied · change Strength to reshape it".into();
        }
    }

    /// Polygon Reduction: its preview is live before Apply (RED-004), so a
    /// click keeps a changed preview as Apply does and the tool stays
    /// armed for the next reduction. A click with nothing changed yet (the
    /// first one initializes the mesh) keeps nothing.
    fn click_apply_reduction(&mut self) {
        let changed = self
            .editor
            .session
            .reduction
            .as_ref()
            .and_then(|r| r.source.as_ref())
            .is_some_and(|source| source.scene != self.editor.scene);
        if changed && self.run_ok(Command::Apply) {
            self.ready_reduction();
            self.status =
                "Polygon Reduction applied · drag or type a Number to reduce again".into();
        }
    }
}
