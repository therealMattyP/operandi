//! The work plane's own axes (Work Plane spec WP-01): X and Z lie in the
//! plane, Y is its normal. An unturned plane has `rotation: None` and only
//! faces major plane `plane`, as the automatic one does; a plane turned
//! onto a selection, also one that ends up upright, stores its turn in
//! `rotation` (native version 95). The flat views turn only for a stored
//! turn (WP-90, WP-95). `plane` then names the major plane nearest it, which
//! the curve and pen tools still use. New shapes lie along the full turn
//! (`primitives/on_work_plane.rs`, WPT-10..16).
use crate::Workplane;
use glam::{DMat3, DQuat, DVec3};

/// How far a stored rotation's length may drift from 1 before the plane is
/// refused as damaged (a JSON round trip keeps it far closer).
const UNIT_TOLERANCE: f64 = 1e-6;
/// Below this length a direction counts as no direction (cancelled normals,
/// a point lying on a line).
pub const TINY: f64 = 1e-9;
/// A summed normal shorter than this (squared) cancelled out: unit normals
/// that cancel leave about 1e-16, while a real triangle a micrometre
/// across still gives about 1e-12.
const CANCELLED: f64 = 1e-24;

impl Workplane {
    /// The plane's axes as columns: X and Z in the plane, Y its normal.
    pub fn frame(&self) -> DMat3 {
        match self.rotation {
            Some(q) => DMat3::from_quat(q),
            None => major_frame(self.plane),
        }
    }
    /// The plane's normal (its Y axis).
    pub fn normal(&self) -> DVec3 {
        self.frame().y_axis
    }
    /// A fixed plane through `center` with the axes `frame` (columns X,
    /// Y = normal, Z; right-handed). Only the world's own axes are stored
    /// without a rotation.
    pub fn fixed_with_frame(center: DVec3, frame: DMat3) -> Self {
        let plane = crate::workplane_fit::nearest_major_plane(frame.y_axis);
        let rotation = (!frame.abs_diff_eq(DMat3::IDENTITY, TINY))
            .then(|| DQuat::from_mat3(&frame).normalize());
        Self {
            fixed: true,
            plane,
            center,
            rotation,
        }
    }
    /// A fixed plane through `center`, not turned, facing major plane
    /// `plane` (0 XZ, 1 YZ, 2 XY).
    pub fn unturned(center: DVec3, plane: u8) -> Self {
        Self {
            fixed: true,
            plane: plane.min(2),
            center,
            rotation: None,
        }
    }
    /// Whether the plane can be used: a known major plane, a finite centre
    /// and, if turned, a unit rotation.
    pub fn is_valid(&self) -> bool {
        self.plane <= 2
            && self.center.is_finite()
            && self
                .rotation
                .is_none_or(|q| q.is_finite() && (q.length() - 1.).abs() < UNIT_TOLERANCE)
    }
}

/// The axes of major plane `plane` (0 XZ, 1 YZ, 2 XY) with its normal on
/// Y, as `AxisOrientation::Workplane` turns them.
pub fn major_frame(plane: u8) -> DMat3 {
    DMat3::from_cols(
        crate::mesh::orient(DVec3::X, plane),
        crate::mesh::orient(DVec3::Y, plane),
        crate::mesh::orient(DVec3::Z, plane),
    )
}

/// A right-handed frame whose Y is `normal` and whose Z points along
/// `along` as nearly as the plane allows. When `along` lies on the normal
/// (or is zero) the major plane's own Z (then X) is tried instead, so the
/// result is always a valid frame. `None` only for a zero normal.
pub fn frame_from(normal: DVec3, along: DVec3) -> Option<DMat3> {
    let length = normal.length_squared();
    if length.is_nan() || length <= CANCELLED {
        return None;
    }
    let y = normal.normalize_or_zero();
    let major = major_frame(crate::workplane_fit::nearest_major_plane(y));
    let z = [along, major.z_axis, major.x_axis]
        .into_iter()
        .map(|a| (a - y * a.dot(y)).normalize_or_zero())
        .find(|z| z.length_squared() > 0.5)?;
    Some(DMat3::from_cols(y.cross(z), y, z))
}
