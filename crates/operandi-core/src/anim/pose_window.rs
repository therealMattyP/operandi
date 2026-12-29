//! The document posed at earlier times, for steps that look back over a
//! window of frames: the Muscle step's jiggle (muscle.rs, MU-30) and the
//! Python Mesh Op's `history` (meshop_python_history.rs).
//!
//! Poses are kept while what moves things stays the same (the curves,
//! the rig, Setup mode and every value no curve drives), so playing
//! forward poses one new time a frame instead of the whole window again.
//! The memo is shared: two steps looking at the same times pose them
//! once.
use crate::Scene;
use crate::time_tick::Tick;
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, Mutex, Weak};

#[derive(Default)]
struct Posed {
    stamp: Option<Stamp>,
    /// The last document found to match `stamp`. One evaluation asks for
    /// poses many times (a muscle's Muscle step, then each skin's Muscle
    /// Push; every Python op with a history), and every evaluated copy
    /// carries the same document (`Rig::source`), so the check runs once
    /// an evaluation, not once a question. Weak, so the document's memory
    /// can't be reused for another one while this is kept.
    checked: Option<Weak<Scene>>,
    at: HashMap<Tick, Arc<Scene>>,
    /// Counts the times `at` was emptied, so poses worked out without the
    /// lock are kept only if nothing changed meanwhile, and callers can
    /// tell when results they memoised from the poses went stale.
    generation: u64,
}

/// Everything a pose at another time depends on: the curves, the rig,
/// Setup mode, and every value no curve drives.
struct Stamp {
    channels:
        std::collections::BTreeMap<crate::animation::ChannelKey, crate::animation::AnimChannel>,
    rig: crate::rig::Rig,
    setup: bool,
    still: Vec<(u64, Option<u64>, [f64; 9])>,
}

/// Most poses kept before the memo starts over.
const MAX_POSES: usize = 256;

static POSED: LazyLock<Mutex<Posed>> = LazyLock::new(Default::default);

/// The values of `doc` no curve drives (a keyed value's current number
/// is only this frame's pose).
fn still(doc: &Scene) -> Vec<(u64, Option<u64>, [f64; 9])> {
    let keyed: std::collections::HashSet<(u64, usize)> = doc
        .animation
        .channels
        .iter()
        .filter(|(_, c)| !c.curve.is_empty())
        .filter_map(|(k, _)| {
            crate::animation::TRANSFORM_CHANNELS
                .iter()
                .position(|n| *n == k.channel)
                .map(|i| (k.item, i))
        })
        .collect();
    doc.items
        .iter()
        .map(|i| {
            let t = &i.transform;
            let mut values = [0.; 9];
            for (k, value) in values.iter_mut().enumerate() {
                if !keyed.contains(&(i.id, k)) {
                    *value = match k / 3 {
                        0 => t.translation[k % 3],
                        1 => t.rotation[k % 3],
                        _ => t.scale[k % 3],
                    };
                }
            }
            (i.id, i.parent, values)
        })
        .collect()
}

impl Posed {
    /// Forgets every pose unless `doc` (shared as `shared`, when it is an
    /// evaluated copy's document) moves things as the kept poses' did.
    fn check(&mut self, doc: &Scene, shared: Option<&Arc<Scene>>) {
        if let (Some(shared), Some(checked)) = (shared, &self.checked)
            && std::ptr::eq(checked.as_ptr(), Arc::as_ptr(shared))
        {
            return;
        }
        let still = still(doc);
        let same = self.stamp.as_ref().is_some_and(|s| {
            s.setup == doc.animation.setup
                && s.still == still
                && s.channels == doc.animation.channels
                && s.rig == doc.animation.rig
        });
        if !same || self.at.len() > MAX_POSES {
            self.at.clear();
            self.generation += 1;
            self.stamp = Some(Stamp {
                channels: doc.animation.channels.clone(),
                rig: doc.animation.rig.clone(),
                setup: doc.animation.setup,
                still,
            });
        }
        self.checked = shared.map(Arc::downgrade);
    }
}

fn memo() -> std::sync::MutexGuard<'static, Posed> {
    POSED.lock().unwrap_or_else(|e| e.into_inner())
}

/// The document `scene` was evaluated from (a rig keeps it as
/// `Rig::source`), and that shared copy when there is one. Other times
/// are posed from the document, never from an evaluated copy.
pub(crate) fn document(scene: &Scene) -> (&Scene, Option<&Arc<Scene>>) {
    let shared = scene.animation.rig.source.as_ref();
    (shared.map_or(scene, |d| &**d), shared)
}

/// Whether `doc` looks different at other times: some curve has keys,
/// and Setup mode is off.
pub(crate) fn animated(doc: &Scene) -> bool {
    !doc.animation.setup && doc.animation.channels.values().any(|c| !c.curve.is_empty())
}

/// The `steps` frame times before `current`, `frame` apart, oldest first
/// (`current` itself is not in it).
pub(crate) fn times_before(current: Tick, frame: Tick, steps: i64) -> Vec<Tick> {
    (1..=steps)
        .rev()
        .map(|back| Tick(current.0.saturating_sub(frame.0.saturating_mul(back))))
        .collect()
}

/// Checks the memo against `doc` and returns its generation: results a
/// caller memoised from poses of an older generation are stale.
pub(crate) fn generation(doc: &Scene, shared: Option<&Arc<Scene>>) -> u64 {
    let mut m = memo();
    m.check(doc, shared);
    m.generation
}

/// `doc` as it stands at `time`, rig applied.
fn pose(doc: &Scene, time: Tick) -> Arc<Scene> {
    let posed = crate::animation::evaluate_at(doc, time);
    Arc::new(if posed.animation.rig.pieces.is_empty() {
        posed.into_owned()
    } else {
        crate::rig_eval::baked_scene(&posed)
    })
}

/// `doc` posed at each of `times`, from the memo where it has one.
/// `generation` is what [`generation`] returned for `doc`; new poses are
/// kept only while it is still current.
///
/// Times not posed yet (the whole window after a hand move, one a frame
/// while playing) are posed side by side, without the lock: a pose
/// evaluates the rig, and whatever runs it must not find the lock held by
/// its own thread.
pub(crate) fn poses(doc: &Scene, times: &[Tick], generation: u64) -> Vec<Arc<Scene>> {
    let mut window: Vec<Option<Arc<Scene>>> = {
        let m = memo();
        if m.generation == generation {
            times.iter().map(|t| m.at.get(t).cloned()).collect()
        } else {
            vec![None; times.len()]
        }
    };
    if window.iter().any(Option::is_none) {
        {
            use rayon::prelude::*;
            window
                .par_iter_mut()
                .zip(times)
                .filter(|(w, _)| w.is_none())
                .for_each(|(w, &t)| *w = Some(pose(doc, t)));
        }
        let mut m = memo();
        // Kept only if no other document was checked meanwhile.
        if m.generation == generation {
            for (t, w) in times.iter().zip(&window) {
                if let Some(w) = w {
                    m.at.entry(*t).or_insert_with(|| w.clone());
                }
            }
        }
    }
    window.into_iter().flatten().collect()
}
