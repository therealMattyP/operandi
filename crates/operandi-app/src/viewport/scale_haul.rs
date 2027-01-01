//! Scale's drag in empty space (CSC-01..12, measured 2026-12-31). The
//! sideways part of the drag scales one axis of the Action Center's and the
//! up/down part another, each on its own; the third never changes. With
//! Ctrl held at the press only the axis the drag starts along scales. The
//! centre handle is a different drag: it scales all three (CSC-21).
use super::handle_drag::clamp_drag_scale;
use super::*;

/// Pseudo-handle: Scale dragged anywhere off its handles.
pub(crate) const SCALE_HAUL: usize = 35;
/// Pointer travel (points) that is enough for Ctrl to pick its axis
/// (CSC-04: 2 is enough, 1 wasn't tried).
const SCALE_AXIS_PICK_PIXELS: f32 = 2.;

/// The two of `basis`'s axes a drag in the view scales: the one the
/// sideways part drives, then the up/down one. The axis pointing most
/// into the view is left out. An axis running diagonally on screen isn't
/// measured (CSC-Q01): the one nearest to sideways is the sideways one,
/// the way Move's Ctrl drag picks (`pick_axis_among`).
fn haul_axes(basis: glam::DMat3, right: DVec3, up: DVec3) -> [usize; 2] {
    let on_screen = [0, 1, 2].map(|a| {
        let axis = basis.col(a).normalize_or_zero();
        glam::DVec2::new(axis.dot(right), axis.dot(up))
    });
    let into_view = (0..3)
        .min_by(|&a, &b| {
            let (a, b) = (on_screen[a].length_squared(), on_screen[b].length_squared());
            a.total_cmp(&b)
        })
        .unwrap_or(2);
    let (a, b) = ((into_view + 1) % 3, (into_view + 2) % 3);
    let sideways = |a: usize| on_screen[a].normalize_or_zero().x.abs();
    if sideways(a) >= sideways(b) {
        [a, b]
    } else {
        [b, a]
    }
}

impl Operandi {
    /// One sample of Scale's empty-space drag: right and up grow, left and
    /// down shrink, `FREE_SCALE_PER_PX` with or without Ctrl (CSC-03,
    /// CSC-06).
    pub(super) fn update_scale_haul(&mut self, base: Parameters, start: Pos2, p: Pos2) {
        let Some(basis) = self.drag_handle_basis() else {
            return;
        };
        let (_, right, up, _) = self.camera.basis();
        let [sideways, upright] = haul_axes(basis, right, up);
        let mut travel = p - start;
        // Ctrl+Shift drags a copy, by the plain drag's amounts (CSD-02).
        if self.handle_constrain && !self.handle_coarse {
            let Some(axis) = self.scale_haul_lock(travel, basis, [sideways, upright]) else {
                return;
            };
            if axis == sideways {
                travel.y = 0.;
            } else {
                travel.x = 0.;
            }
        }
        let floor = self.scale_floor();
        let mut params = base;
        for (axis, pixels) in [(sideways, travel.x), (upright, -travel.y)] {
            if pixels != 0. {
                params.delta[axis] = clamp_drag_scale(
                    params.delta[axis] + pixels as f64 * FREE_SCALE_PER_PX,
                    floor,
                    params.negative_scale,
                );
            }
        }
        self.publish_handle_params(Tool::Scale, params);
    }

    /// CSC-02/04: which of the two axes a Ctrl drag scales. The first
    /// travel picks it, an exact diagonal the up/down one, and it is kept
    /// until the next press. `None` before the pointer has moved enough.
    fn scale_haul_lock(
        &mut self,
        travel: Vec2,
        basis: glam::DMat3,
        [sideways, upright]: [usize; 2],
    ) -> Option<usize> {
        if self.haul_axis.is_none() && travel.length() >= SCALE_AXIS_PICK_PIXELS {
            let picked = if travel.x.abs() > travel.y.abs() {
                sideways
            } else {
                upright
            };
            self.haul_axis = Some(basis.col(picked));
        }
        let locked = self.haul_axis?;
        let along = |a: usize| basis.col(a).dot(locked).abs();
        Some(if along(sideways) >= along(upright) {
            sideways
        } else {
            upright
        })
    }
}
