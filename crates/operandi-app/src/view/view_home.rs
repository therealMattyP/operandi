//! Views start at the default look (Jason, 2026-12-28): when the app opens
//! and in a new scene, never at the angle they were last turned to.
//!
//! A view keeps its type (Perspective, Top, ...) and its lock; its angle,
//! position, zoom and lens are the default ones. Within a session, layouts
//! still come back exactly as they were left (UIC-198).
use crate::camera::{Camera, ViewPose};

impl Camera {
    /// This view at the default look for its type. A Camera or Light view
    /// keeps looking through its item; the view it goes back to is at the
    /// default look.
    pub(crate) fn at_home(&self) -> Self {
        if self.looks_through() {
            return Self {
                own_view: self.own_view.map(|own| Self::home_pose(own.view)),
                ..self.clone()
            };
        }
        let mut home = Self::default();
        home.restore_pose(Self::home_pose(self.view));
        // A fresh lock: the old one remembers where the view was.
        home.lock = self.lock.map(|_| Default::default());
        home
    }

    fn home_pose(view: crate::camera::View) -> ViewPose {
        ViewPose {
            view,
            ..Self::default().pose()
        }
    }
}

impl crate::Operandi {
    /// A new scene opened: every view of it goes to the default look.
    pub(crate) fn views_to_home(&mut self) {
        self.camera = self.camera.at_home();
        for camera in self.cameras.values_mut() {
            *camera = camera.at_home();
        }
    }
}

#[cfg(test)]
#[path = "view_home_tests.rs"]
mod tests;
