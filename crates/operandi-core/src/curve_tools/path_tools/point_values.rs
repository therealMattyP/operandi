//! What each path point carries besides its place: Bank Angle (ESR-07) and,
//! on a B-Spline, Weight (ESR-09). They are kept in lists beside the points
//! that may be shorter than them (a missing value is 0), so the points can
//! be added to without touching these.
use super::{PathCurve, PathKind};
use crate::Result;

impl PathCurve {
    /// Stored points for each path point: a Bezier's anchors carry two
    /// handles, the other kinds have only the points.
    fn stored_per_point(&self) -> usize {
        if self.kind == PathKind::Bezier { 3 } else { 1 }
    }
    /// The path point that stored point `index` belongs to: itself, or a
    /// Bezier handle's anchor.
    pub fn point_of(&self, index: usize) -> usize {
        let per = self.stored_per_point();
        let point = (index + per / 2) / per;
        // A closed Bezier ends with its first anchor's handle.
        point % self.point_count().max(1)
    }
    /// How many path points there are (a Bezier's anchors).
    pub fn point_count(&self) -> usize {
        let per = self.stored_per_point();
        if per == 3 && self.closed && self.points.len() >= per {
            return self.points.len() / per;
        }
        self.points.len().div_ceil(per)
    }
    /// Path point `i`'s Bank Angle, degrees.
    pub fn point_bank(&self, i: usize) -> f64 {
        self.banks.get(i).copied().unwrap_or(0.)
    }
    pub fn set_point_bank(&mut self, i: usize, degrees: f64) {
        set(&mut self.banks, i, degrees);
    }
    /// Point `i`'s Weight, 0 = 0 %.
    pub fn weight(&self, i: usize) -> f64 {
        self.weights.get(i).copied().unwrap_or(0.)
    }
    pub fn set_weight(&mut self, i: usize, weight: f64) {
        set(&mut self.weights, i, weight);
    }
    /// Refuses values no path can be drawn with.
    pub(super) fn check_point_values(&self) -> Result<()> {
        if self.banks.iter().any(|b| !b.is_finite()) {
            return Err("Bank Angle must be a finite number".into());
        }
        if self.weights.iter().any(|w| !w.is_finite()) {
            return Err("Weight must be a finite number".into());
        }
        Ok(())
    }
    /// Takes path point `i`'s values out, after the point itself: the later
    /// points keep theirs.
    pub fn forget_point(&mut self, i: usize) {
        for list in [&mut self.banks, &mut self.weights] {
            if i < list.len() {
                list.remove(i);
            }
        }
    }
    /// Removes every point, with the values they carried.
    pub fn clear_points(&mut self) {
        self.points.clear();
        self.banks.clear();
        self.weights.clear();
    }
    /// Whether path point `i`'s Bank Angle turns anything. A B-Spline's
    /// spans take the angles of its first points in order, one a span, so an
    /// open one never reaches its last two (measured with 4, 5 and 7 points).
    pub fn bank_counts(&self, i: usize) -> bool {
        match self.kind {
            PathKind::Bezier => false,
            PathKind::BSpline if !self.closed => i + 2 < self.points.len(),
            _ => i < self.points.len(),
        }
    }
    /// The roll `along` the path (in spans from its start), degrees: every
    /// span turns evenly by the curve's parameter from one point's angle to
    /// the next's, however long it is; a closed path's last span turns back
    /// to the first point's. The whole path's own Bank comes on top.
    pub(super) fn bank_at(&self, along: f64) -> f64 {
        let n = self.points.len();
        // On a Bezier path it isn't measured yet (ESR-07 c).
        if n == 0 || self.banks.is_empty() || self.kind == PathKind::Bezier {
            return self.bank;
        }
        // Start Control: the path starts on the second point.
        let first = usize::from(self.kind == PathKind::Curve && self.start_control && !self.closed);
        let from = first + along.floor().max(0.) as usize;
        let to = if self.closed {
            (from + 1) % n
        } else {
            from + 1
        };
        let (a, b) = (self.point_bank(from), self.point_bank(to));
        self.bank + a + (b - a) * along.fract()
    }
    /// Turns every roll the other way: a mirrored path turns left where the
    /// path turns right, so both sides stay each other's mirror image.
    pub(super) fn reverse_rolls(&mut self) {
        self.bank = -self.bank;
        self.twist = -self.twist;
        for bank in &mut self.banks {
            *bank = -*bank;
        }
    }
}

fn set(list: &mut Vec<f64>, i: usize, value: f64) {
    if i >= list.len() {
        list.resize(i + 1, 0.);
    }
    list[i] = value;
}
