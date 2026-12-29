//! The pose a Storm view's picture shows (#1229).
//!
//! Storm draws in its own process, so its picture of a moving scene (a
//! drag, playback) is a few frames behind the scene itself. Operandi's
//! selection wire, points and selected polygons used to follow the scene
//! and so drifted off Storm's surfaces while anything moved. Now a Storm
//! view draws them from the scene the shown picture was made from, with
//! the selection as it is now, until the picture catches up
//! (provisional: Jason may prefer the wire to lead instead).
//!
//! Each snapshot job carries a copy of the scene as the view draws it
//! (copies share their meshes). The snapshot builder records, for every
//! job it sends, the scene edit number the helper gives it; a picture
//! names the last edit it shows, so the view can look its scene up.
//!
//! The camera goes the same way ([`SentViews`]): a picture names the view
//! it was drawn from, and everything Operandi draws over it (wire, grid,
//! handles) goes through that camera. Through the camera as it is now, a
//! rotation's wire ran ahead of the model and sank into the picture's
//! older depth.
use crate::Camera;
use operandi_core::Scene;
use operandi_core::kit_live::LiveView;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Scenes kept for pictures still to come. A picture is at most a few
/// edits behind; older ones are dropped as newer pictures arrive.
const KEEP: usize = 16;

/// Views kept for pictures still to come: several seconds of a drag, for a
/// scene whose pictures take that long. One is a camera, so they are small.
const KEEP_VIEWS: usize = 1024;

/// A camera sent to the helper, as the helper and the depth mapping of
/// its picture take it (`live_view`).
#[derive(Clone)]
pub(super) struct SentView {
    /// The helper's number for it (`LiveSession::view_seq`).
    pub(super) seq: u64,
    pub(super) camera: Camera,
    pub(super) live: LiveView,
    pub(super) perspective: bool,
    pub(super) near_or_range: f32,
}

/// The cameras one Storm view sent, oldest first.
#[derive(Default)]
pub(super) struct SentViews {
    sent: VecDeque<SentView>,
    /// The one the shown picture was drawn from.
    shown: Option<SentView>,
}

impl SentViews {
    pub(super) fn record(&mut self, view: SentView) {
        self.sent.push_back(view);
        while self.sent.len() > KEEP_VIEWS {
            self.sent.pop_front();
        }
    }

    /// A new picture came, drawn from view `seq`: that view, if known.
    /// Pictures only move forward, so older views are dropped.
    pub(super) fn picture_came(&mut self, seq: u64) -> Option<&SentView> {
        self.sent.retain(|v| v.seq >= seq);
        if let Some(view) = self.sent.front().filter(|v| v.seq == seq) {
            self.shown = Some(view.clone());
        } else if self.shown.as_ref().is_some_and(|v| v.seq != seq) {
            self.shown = None;
        }
        self.shown.as_ref()
    }

    /// The camera the shown picture was drawn from, when it isn't `live`
    /// (the view's camera now, as `live_view` gives it).
    pub(super) fn behind(&self, live: &LiveView) -> Option<&Camera> {
        let shown = self.shown.as_ref()?;
        (shown.live != *live).then_some(&shown.camera)
    }
}

/// A job the snapshot builder sent.
pub(super) struct Sent {
    /// The job's number (`Poses::queued` when it was queued).
    job: u64,
    /// The helper's scene edit number once it was sent
    /// (`LiveSession::scene_seq`).
    scene_seq: u64,
    scene: Arc<Scene>,
}

/// The jobs sent, shared with the snapshot builder.
pub(super) type SentList = Arc<Mutex<VecDeque<Sent>>>;

/// Record that job `job`, drawn from `scene`, went to the helper as its
/// scene edit `scene_seq` (or changed nothing: then the edit before).
pub(super) fn record(sent: &SentList, job: u64, scene_seq: u64, scene: Arc<Scene>) {
    let mut sent = sent.lock().unwrap_or_else(|e| e.into_inner());
    sent.push_back(Sent {
        job,
        scene_seq,
        scene,
    });
    while sent.len() > KEEP {
        sent.pop_front();
    }
}

/// One Storm view's poses.
#[derive(Default)]
pub(super) struct Poses {
    pub(super) sent: SentList,
    /// The newest job queued.
    pub(super) queued: u64,
    /// The scene was still changing when last looked at: it may have moved
    /// on since the newest job, whose picture is then behind it too.
    pub(super) moving: bool,
    /// The last scene edit the shown picture includes.
    picture_seq: Option<u64>,
    /// The job and scene the shown picture was drawn from.
    shown: Option<(u64, Arc<Scene>)>,
}

impl Poses {
    /// The number the next job takes.
    pub(super) fn next_job(&self) -> u64 {
        self.queued + 1
    }

    /// A new picture came, showing scene edits up to `scene_seq`.
    pub(super) fn picture_came(&mut self, scene_seq: u64) {
        self.picture_seq = Some(scene_seq);
    }

    /// Look up the shown picture's scene: the newest job it includes.
    /// Each frame, as the builder may record a job after its picture came
    /// (a job that changed nothing shares the edit before it).
    pub(super) fn update(&mut self) {
        let Some(seq) = self.picture_seq else { return };
        let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
        let Some(newest) = sent
            .iter()
            .filter(|s| s.scene_seq <= seq)
            .max_by_key(|s| (s.scene_seq, s.job))
        else {
            return;
        };
        let (job, scene_seq) = (newest.job, newest.scene_seq);
        self.shown = Some((job, Arc::clone(&newest.scene)));
        // Pictures only move forward: older scenes are no longer needed.
        sent.retain(|s| s.scene_seq >= scene_seq);
    }

    /// The scene to draw Operandi's layers from while the picture is
    /// behind `live`: the picture's, with `live`'s selection. `None` when
    /// the picture is current, or when the selection can't apply to the
    /// picture's meshes (their point or polygon counts changed since).
    pub(super) fn behind(&self, live: &Scene) -> Option<Scene> {
        let (job, pose) = self.shown.as_ref()?;
        if (*job == self.queued && !self.moving) || !same_counts(pose, live) {
            return None;
        }
        let mut scene = Scene::clone(pose);
        scene.selection = live.selection.clone();
        Some(scene)
    }
}

/// Whether every item of `live` that `pose` also has keeps its point and
/// polygon counts there, so `live`'s selection means the same in both.
fn same_counts(pose: &Scene, live: &Scene) -> bool {
    live.items.iter().all(|item| {
        pose.item(item.id).is_none_or(|old| {
            old.mesh.point_count() == item.mesh.point_count()
                && old.mesh.polygon_count() == item.mesh.polygon_count()
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene_with_x(x: f64) -> Scene {
        let mut scene = crate::tests::box_app().editor.scene;
        let id = scene.items[0].id;
        scene.item_mut(id).unwrap().transform.translation.x = x;
        scene
    }

    fn sent(poses: &mut Poses, scene_seq: u64, x: f64) {
        poses.queued += 1;
        record(
            &poses.sent,
            poses.queued,
            scene_seq,
            Arc::new(scene_with_x(x)),
        );
    }

    /// While the picture is behind, the pose is the picture's scene with
    /// the live selection; once it catches up, the live scene draws.
    #[test]
    fn a_picture_behind_the_scene_keeps_its_pose() {
        let mut poses = Poses::default();
        let mut live = scene_with_x(3.);
        live.selection.mode = operandi_core::Mode::Polygon;
        live.selection.faces = vec![0u32, 2].into();
        assert!(poses.behind(&live).is_none(), "no picture yet");
        sent(&mut poses, 1, 1.);
        sent(&mut poses, 2, 2.);
        sent(&mut poses, 3, 3.);
        poses.picture_came(1);
        poses.update();
        let pose = poses.behind(&live).expect("the picture shows edit 1");
        assert_eq!(pose.items[0].transform.translation.x, 1.);
        assert_eq!(pose.selection, live.selection);
        poses.picture_came(3);
        poses.update();
        assert!(poses.behind(&live).is_none(), "caught up");
    }

    /// A job that changed nothing shares the edit before it; recorded
    /// after its picture came, it still counts as shown.
    #[test]
    fn a_job_recorded_after_its_picture_still_catches_up() {
        let mut poses = Poses::default();
        let live = scene_with_x(2.);
        sent(&mut poses, 1, 1.);
        poses.picture_came(1);
        poses.update();
        sent(&mut poses, 1, 2.);
        assert!(poses.behind(&live).is_some());
        poses.update();
        assert!(poses.behind(&live).is_none());
    }

    /// Between two looks at a scene that keeps changing (a drag), the
    /// newest job's picture is behind too: drawn live there, the wire
    /// jumped ahead and back.
    #[test]
    fn a_moving_scene_stays_on_the_picture_between_jobs() {
        let mut poses = Poses::default();
        sent(&mut poses, 1, 1.);
        poses.picture_came(1);
        poses.update();
        poses.moving = true;
        let pose = poses.behind(&scene_with_x(1.5)).expect("still moving");
        assert_eq!(pose.items[0].transform.translation.x, 1.);
        poses.moving = false;
        assert!(poses.behind(&scene_with_x(1.)).is_none(), "at rest");
    }

    /// Overlays go through the camera of the shown picture, not through
    /// one sent since, whichever views the helper skipped.
    #[test]
    fn a_picture_names_the_camera_it_was_drawn_from() {
        let rect = eframe::egui::Rect::from_min_size(
            eframe::egui::Pos2::ZERO,
            eframe::egui::vec2(800., 600.),
        );
        let mut base = crate::tests::box_app().camera;
        base.view = crate::camera::View::Perspective;
        let at = |step: u32| {
            let mut camera = base.clone();
            camera.yaw += 0.1 * f64::from(step);
            let (live, perspective, near_or_range) =
                crate::storm_view::live_view(&camera, rect, [800, 600]);
            SentView {
                seq: u64::from(step),
                camera,
                live,
                perspective,
                near_or_range,
            }
        };
        let mut views = SentViews::default();
        assert!(views.behind(&at(1).live).is_none(), "no picture yet");
        for step in 1..=4 {
            views.record(at(step));
        }
        // The helper skipped view 1; the camera is at 4 by now.
        assert!(views.picture_came(2).is_some());
        let shown = views.behind(&at(4).live).expect("two views behind");
        assert_eq!(shown.yaw, at(2).camera.yaw);
        // Another picture of the same view (textures loaded) keeps it.
        assert!(views.picture_came(2).is_some());
        assert_eq!(views.behind(&at(4).live).unwrap().yaw, at(2).camera.yaw);
        views.picture_came(4);
        assert!(views.behind(&at(4).live).is_none(), "caught up");
    }

    /// A mesh whose polygons changed since the picture draws live: the
    /// selection's polygon numbers would not mean the same there.
    #[test]
    fn changed_topology_draws_live() {
        let mut poses = Poses::default();
        sent(&mut poses, 1, 1.);
        sent(&mut poses, 2, 2.);
        poses.picture_came(1);
        poses.update();
        let mut live = scene_with_x(2.);
        let id = live.items[0].id;
        let mesh = live.item_mut(id).unwrap().mesh.shared_mut();
        let first = mesh.faces[0].clone();
        mesh.faces.push(first);
        assert!(poses.behind(&live).is_none());
    }
}
