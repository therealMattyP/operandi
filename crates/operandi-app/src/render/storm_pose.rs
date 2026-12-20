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
use operandi_core::Scene;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// Scenes kept for pictures still to come. A picture is at most a few
/// edits behind; older ones are dropped as newer pictures arrive.
const KEEP: usize = 16;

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
        if *job == self.queued || !same_counts(pose, live) {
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
