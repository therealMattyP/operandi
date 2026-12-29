//! Moving the work plane by hand (Work Plane spec WP-14, WP-29..33):
//! Rotate, Offset, Walk, Edit (typed centre and angles), and the planes
//! fitted to a surface point or to the view. Every result is a fixed plane
//! except one edited back to the origin with no turn, which is automatic
//! again (WP-14). The app turns each into one `Command::Workplane`, so
//! each is an undo step.
use crate::workplane_frame::{TINY, frame_from};
use crate::{RotationOrder, Workplane};
use glam::{DMat3, DQuat, DVec3};

/// The order the Edit fields' angles apply in (WP-32): Y first, then X,
/// then Z, each about a fixed world axis.
pub const EDIT_ORDER: RotationOrder = RotationOrder::Yxz;

/// The plane as it acts now: a fixed plane as stored, an automatic one
/// on `view_plane` (the major plane the view picked) through its centre.
pub fn effective(plane: &Workplane, view_plane: u8) -> Workplane {
    if plane.fixed {
        return plane.clone();
    }
    Workplane::unturned(plane.center, view_plane)
}

/// WP-30: turned by `degrees` about its own axis `axis` (0 X, 1 Y, 2 Z),
/// through its origin. A positive angle turns the way the reference does
/// (Jason, 2026-12-06: copy it): about X, the plane's normal tips toward
/// world -Z, the opposite of the right-hand rule.
pub fn rotated(plane: &Workplane, axis: usize, degrees: f64) -> Workplane {
    let local = [DVec3::X, DVec3::Y, DVec3::Z][axis.min(2)];
    let turn = DMat3::from_axis_angle(local, -degrees.to_radians());
    Workplane::fixed_with_frame(plane.center, orthonormal(plane.frame() * turn))
}

/// WP-31: moved `distance` along its own axis `axis`.
pub fn offset(plane: &Workplane, axis: usize, distance: f64) -> Workplane {
    Workplane {
        fixed: true,
        center: plane.center + plane.frame().col(axis.min(2)) * distance,
        ..plane.clone()
    }
}

/// WP-33: one step along its normal (Out positive, In negative).
pub fn walked(plane: &Workplane, step: f64) -> Workplane {
    offset(plane, 1, step)
}

/// WP-88 (Alt+O): an unturned plane, whatever the plane was before. It
/// faces the scene axis closest to `forward` (the view's direction), at
/// `point`'s place along that axis; the centre's other two values are 0.
pub fn unturned_at(point: DVec3, forward: DVec3) -> Workplane {
    let plane = crate::workplane_fit::nearest_major_plane(forward);
    let axis = crate::mesh::orient(DVec3::Y, plane).abs();
    Workplane {
        fixed: true,
        plane,
        center: point * axis,
        rotation: None,
    }
}

/// WP-29: through `point` on a surface whose normal there is `normal`;
/// the plane's Z keeps as near its old direction as the new plane allows.
pub fn on_surface(plane: &Workplane, point: DVec3, normal: DVec3) -> Option<Workplane> {
    let frame = frame_from(normal, plane.frame().z_axis)?;
    Some(Workplane::fixed_with_frame(point, frame))
}

/// WP-29b: parallel to the screen, with X to screen right and Z up,
/// through `focus` (provisional, WP-Q6: the point the view orbits).
/// In the right-handed X/Y/Z frame, Y then points along the view direction.
pub fn facing_view(forward: DVec3, up: DVec3, focus: DVec3) -> Option<Workplane> {
    let frame = frame_from(forward, up)?;
    Some(Workplane::fixed_with_frame(focus, frame))
}

/// WP-32: the centre and angles (degrees, `EDIT_ORDER`) the Edit fields
/// show for `plane`.
pub fn edit_values(plane: &Workplane) -> (DVec3, DVec3) {
    let q = DQuat::from_mat3(&plane.frame()).normalize();
    let angles = EDIT_ORDER.angles(q);
    (plane.center, tidy(angles * (180. / std::f64::consts::PI)))
}

/// WP-32, WP-14: the plane the Edit fields give. All six at zero is the
/// automatic plane again (button grey); anything else is fixed.
pub fn from_edit_values(center: DVec3, degrees: DVec3) -> Option<Workplane> {
    if !center.is_finite() || !degrees.is_finite() {
        return None;
    }
    if center == DVec3::ZERO && degrees == DVec3::ZERO {
        return Some(Workplane::default());
    }
    let q = EDIT_ORDER.quat(degrees * (std::f64::consts::PI / 180.));
    Some(Workplane::fixed_with_frame(
        center,
        orthonormal(DMat3::from_quat(q)),
    ))
}

/// Angles a hair from a whole number of degrees, shown as that number
/// (a quarter turn reads 90, not 89.99999999999999).
fn tidy(degrees: DVec3) -> DVec3 {
    degrees.map(|d| {
        let r = d.round();
        let d = if (d - r).abs() < TINY { r } else { d };
        if d == 0. { 0. } else { d }
    })
}

/// `frame` with its axes made exactly square again (turns pile up
/// rounding): Y kept, Z made square to it, X from the two.
fn orthonormal(frame: DMat3) -> DMat3 {
    let y = frame.y_axis.normalize_or_zero();
    let z = (frame.z_axis - y * frame.z_axis.dot(y)).normalize_or_zero();
    DMat3::from_cols(y.cross(z), y, z)
}
