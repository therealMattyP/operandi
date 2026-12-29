//! Flat views on a fixed work plane (WP-90..100).
//!
//! While the work plane is fixed, Top, Bottom, Front, Back, Left and Right
//! look along the plane's axes instead of the world's, and their pan and
//! zoom count from the plane's centre. The numbers themselves stay: a view
//! panned 3 m along X is still panned 3 m along X, now the plane's.
//!
//! `Camera::target` is always a world point. When the plane changes,
//! `face_work_plane` moves it to the same numbers on the new plane.
//! Perspective, Orthographic, Camera and Light views only remember the
//! plane, so one switched to Top keeps the scene point in its middle.
use crate::camera::Camera;
use glam::{DMat3, DVec3};

/// The axis square to a construction plane.
pub(crate) fn plane_normal(plane: u8) -> usize {
    match plane {
        1 => 0,
        2 => 2,
        _ => 1,
    }
}

/// A fixed work plane: its centre and its axes in the world (columns X,
/// normal, Z).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlaneFrame {
    pub center: DVec3,
    pub axes: DMat3,
}

impl PlaneFrame {
    /// Axes whose X-Z plane is plane `plane` (0 XZ, 1 YZ, 2 XY) of this
    /// frame: what a grid lies on.
    pub fn grid_axes(self, plane: u8) -> DMat3 {
        let DMat3 {
            x_axis: x,
            y_axis: y,
            z_axis: z,
        } = self.axes;
        match plane {
            1 => DMat3::from_cols(y, x, z),
            2 => DMat3::from_cols(x, z, y),
            _ => self.axes,
        }
    }
    pub fn to_world(self, p: DVec3) -> DVec3 {
        self.center + self.axes * p
    }
    /// The axes are square and unit long, so the transpose undoes them.
    pub fn numbers_of(self, p: DVec3) -> DVec3 {
        self.axes.transpose() * (p - self.center)
    }
}

/// `target`, counted on `old`, at the same numbers on `new` (no plane: in
/// the world).
fn carried(target: DVec3, old: Option<PlaneFrame>, new: Option<PlaneFrame>) -> DVec3 {
    let numbers = old.map_or(target, |plane| plane.numbers_of(target));
    new.map_or(numbers, |plane| plane.to_world(numbers))
}

impl Camera {
    /// The plane this view is turned onto: a flat view's, while the work
    /// plane is fixed.
    pub fn turned(&self) -> Option<PlaneFrame> {
        self.work_plane.filter(|_| self.is_fixed())
    }

    /// This view as it looks along the world's axes.
    pub fn unturned(&self) -> Self {
        Self {
            work_plane: None,
            ..self.clone()
        }
    }

    /// Turn onto `plane` (`None`: back to the world), keeping the pan and
    /// zoom numbers (WP-91..93).
    pub fn face_work_plane(&mut self, plane: Option<PlaneFrame>) {
        let old = std::mem::replace(&mut self.work_plane, plane);
        if old == plane {
            return;
        }
        if self.is_fixed() {
            self.target = carried(self.target, old, plane);
            if let Some(lock) = &mut self.lock {
                lock.carry(|target| carried(target, old, plane));
            }
        }
        if let Some(pose) = &mut self.own_view
            && pose.view.is_flat()
        {
            pose.target = carried(pose.target, old, plane);
        }
    }

    /// The pan numbers: the target as this view counts it, from the plane
    /// it is turned onto or else in the world.
    pub fn own_target(&self) -> DVec3 {
        self.turned()
            .map_or(self.target, |plane| plane.numbers_of(self.target))
    }

    /// The world normal of plane `plane` (0 XZ, 1 YZ, 2 XY) in this view's
    /// axes: the work plane's in a turned view, the world's in any other.
    pub fn plane_normal(&self, plane: u8) -> DVec3 {
        let axis = plane_normal(plane);
        match self.turned() {
            Some(frame) => frame.axes.col(axis),
            None => DVec3::AXES[axis],
        }
    }

    /// The plane (0 XZ, 1 YZ, 2 XY) of `axes` this view looks at most
    /// squarely.
    pub fn plane_faced(&self, axes: DMat3) -> u8 {
        let f = (axes.transpose() * self.basis().3).abs();
        if f.y >= f.x && f.y >= f.z {
            0
        } else if f.x >= f.z {
            1
        } else {
            2
        }
    }
}

impl crate::Operandi {
    /// The scene's work plane as the views see it; `None` while automatic.
    /// Lock Preferred Plane alone is still automatic (WP-95).
    fn fixed_plane_frame(&self) -> Option<PlaneFrame> {
        let scene = &self.editor.scene;
        (scene.workplane.fixed && scene.workplane.is_valid()).then(|| PlaneFrame {
            center: scene.workplane_origin(),
            // An unturned plane only moves the views, whichever way it
            // faces.
            axes: scene
                .workplane
                .rotation
                .map_or(DMat3::IDENTITY, DMat3::from_quat),
        })
    }

    /// Turn every open flat view onto the scene's work plane, or back
    /// (WP-92). Run before the views draw, so any way the plane changed
    /// (a command, Undo, another scene's tab) counts.
    pub(crate) fn face_work_plane(&mut self) {
        let plane = self.fixed_plane_frame();
        self.camera.face_work_plane(plane);
        for camera in self.cameras.values_mut() {
            camera.face_work_plane(plane);
        }
    }
}
