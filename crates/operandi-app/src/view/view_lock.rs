//! Locking flat views together (LV-01..37; the maintainer, 2026-12-22).
//!
//! Locked Top, Bottom, Front, Back, Left and Right views zoom by the same
//! ratio and pan together along the world axes they share. Whatever moved
//! a view (a drag, the wheel, a key, a 3D mouse, Fit), `follow_locked_views`
//! compares each locked view with where it was when last looked at, once
//! per frame after the views have drawn, and moves the others to match.
//! So no navigation path needs to know about locks.
//!
//! The lock travels with the view's `Camera`: into another scene's tab, a
//! stashed layout and the layout file (as on or off, `layouts.rs`).
use crate::camera::{Camera, MAX_DISTANCE, MIN_DISTANCE, View};
use crate::*;
use glam::DVec3;
use operandi_core::command_line;
use operandi_core::command_runtime::CommandState;

/// LV-08: `[value:bool] [jump:bool=true]`; bare toggles.
pub(crate) const COMMAND: &str = "operandi.view3d.lockFlatView";
/// Why the command is greyed in the other view types.
const NOT_FLAT: &str = "Only Top, Bottom, Front, Back, Left and Right views can be locked";
/// A zoom ratio this close to 1 is rounding, not a zoom.
const SAME_ZOOM: f64 = 1e-12;

/// A locked view's lock (`Camera::lock`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ViewLock {
    /// The view as last looked at; `None` until a locked view first draws.
    seen: Option<Seen>,
    /// When it last moved on its own while locked, and when it was locked
    /// (`CornerState::lock_clock`): LV-20's order. 0: not since opening.
    navigated: u64,
    locked: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Seen {
    view: View,
    target: DVec3,
    distance: f64,
    lens: f64,
    /// The pane's height in points when it last drew.
    height: f64,
}

impl Seen {
    fn of(camera: &Camera, height: f64) -> Self {
        Self {
            view: camera.view,
            target: camera.target,
            distance: camera.distance,
            lens: camera.lens,
            height,
        }
    }
}

impl ViewLock {
    /// The work plane the view is turned onto changed, which isn't a pan.
    pub(super) fn carry(&mut self, carried: impl Fn(DVec3) -> DVec3) {
        if let Some(seen) = &mut self.seen {
            seen.target = carried(seen.target);
        }
    }
}

/// One view's own movement, for the others to follow.
struct Move {
    /// The view that moved.
    key: u32,
    /// Its zoom, new world units per point over old.
    ratio: f64,
    /// How far its centre went (world).
    pan: DVec3,
    /// The axes it shows (world directions).
    axes: [DVec3; 2],
    /// It ended closer than a zoom goes: Fit on something tiny. The limit
    /// doesn't stop Fit, so it doesn't stop the views following it either.
    past_limit: bool,
}

/// The two axes a flat view shows (its right and up): the world's, or the
/// fixed work plane's.
fn shown_axes(camera: &Camera) -> [DVec3; 2] {
    let (_, right, up, _) = camera.basis();
    [right, up]
}

/// Whether a view with `axes` shows axis `axis` (either way round).
fn shows(axes: [DVec3; 2], axis: DVec3) -> bool {
    // Flat views share one set of axes, so the dot is 0 or ±1.
    axes.iter().any(|a| a.dot(axis).abs() > 0.5)
}

impl Camera {
    /// Whether the lock button applies: one of the six flat views.
    pub(crate) fn can_lock(&self) -> bool {
        self.is_fixed() && !self.looks_through()
    }

    /// A copy for a new view, which starts unlocked (LV-03).
    pub(crate) fn unlocked(&self) -> Self {
        Self {
            lock: None,
            ..self.clone()
        }
    }

    /// LV-30: a locked view's pane now has `height`. Returns the height to
    /// keep the world scale from, if it changed.
    fn locked_height_before(&self, height: f64) -> Option<f64> {
        let seen = self.lock?.seen?;
        (seen.height != height).then_some(seen.height)
    }

    /// Note the locked view's pane height as it draws. `scaled` is the
    /// factor its distance just took to keep its world scale, which isn't
    /// navigation.
    fn note_locked_height(&mut self, height: f64, scaled: f64) {
        let fresh = Seen::of(self, height);
        if let Some(lock) = &mut self.lock {
            let seen = lock.seen.get_or_insert(fresh);
            if seen.height != height {
                seen.distance *= scaled;
                seen.height = height;
            }
        }
    }

    /// What the view did on its own since last looked at.
    fn own_move(&self, key: u32) -> Option<Move> {
        let seen = self.lock?.seen?;
        if seen.view != self.view {
            return None;
        }
        let ratio = (self.distance / self.lens) / (seen.distance / seen.lens);
        let pan = self.target - seen.target;
        ((ratio - 1.).abs() > SAME_ZOOM || pan != DVec3::ZERO).then(|| Move {
            key,
            ratio,
            pan,
            axes: shown_axes(self),
            past_limit: self.distance < MIN_DISTANCE && self.distance < seen.distance,
        })
    }

    /// The zoom ratios this view can take without passing its limits.
    fn ratio_limits(&self) -> (f64, f64) {
        (
            (MIN_DISTANCE / self.distance).min(1.),
            (MAX_DISTANCE / self.distance).max(1.),
        )
    }

    /// LV-10, LV-11: move along with another locked view.
    fn follow(&mut self, moved: &Move) {
        self.distance *= moved.ratio;
        for axis in shown_axes(self) {
            if shows(moved.axes, axis) {
                self.target += axis * moved.pan.dot(axis);
            }
        }
    }

    /// Take where the view is now as looked at.
    fn note_seen(&mut self) {
        let camera = Seen::of(self, 0.);
        if let Some(lock) = &mut self.lock
            && let Some(seen) = &mut lock.seen
        {
            *seen = Seen {
                height: seen.height,
                ..camera
            };
        }
    }

    /// LV-20: the order locked views are matched in: the last navigated,
    /// else the last locked.
    fn lock_order(&self) -> (u64, u64) {
        self.lock.map_or((0, 0), |l| (l.navigated, l.locked))
    }

    /// LV-20..22: match the `others` (locked, latest first). `height` is
    /// this view's pane height. Depth along the viewing axis stays.
    fn jump_to(&mut self, others: &[Camera], height: f64) {
        let scale = others.iter().find_map(|c| {
            let seen = c.lock?.seen?;
            Some(c.distance / (seen.height * c.lens))
        });
        if let Some(scale) = scale
            && height > 1.
        {
            self.distance = (scale * height * self.lens).min(MAX_DISTANCE);
        }
        for axis in shown_axes(self) {
            if let Some(other) = others.iter().find(|c| shows(shown_axes(c), axis)) {
                self.target += axis * (other.target - self.target).dot(axis);
            }
        }
    }
}

/// LV-16: the zoom ratio every locked view can take, `moved.ratio` if none
/// would pass its limit.
fn allowed_ratio(moved: &Move, followers: &[&Camera]) -> f64 {
    if moved.past_limit {
        return moved.ratio;
    }
    let (low, high) = followers
        .iter()
        .map(|c| c.ratio_limits())
        .fold((0_f64, f64::INFINITY), |a, b| (a.0.max(b.0), a.1.min(b.1)));
    moved.ratio.clamp(low, high)
}

/// Move the locked views in `cameras` along with the ones that moved.
/// Returns whether any did.
fn follow_all(cameras: &mut BTreeMap<u32, Camera>, clock: &mut u64) -> bool {
    let moves: Vec<Move> = cameras
        .iter()
        .filter_map(|(&key, camera)| camera.own_move(key))
        .collect();
    let moved_keys: Vec<u32> = moves.iter().map(|m| m.key).collect();
    let mut any = false;
    for mut moved in moves {
        let key = moved.key;
        // Views that moved on their own this frame aren't moved again.
        let follows =
            |key: &u32, c: &Camera| c.lock.is_some() && c.can_lock() && !moved_keys.contains(key);
        let followers: Vec<&Camera> = cameras
            .iter()
            .filter(|(k, c)| follows(k, c))
            .map(|(_, c)| c)
            .collect();
        any |= !followers.is_empty();
        let ratio = allowed_ratio(&moved, &followers);
        if ratio != moved.ratio {
            // The view itself stops there too, and the part of its pan the
            // zoom made (Zoom at Cursor) shrinks with the zoom.
            let part = (1. - ratio) / (1. - moved.ratio);
            if let Some(camera) = cameras.get_mut(&key) {
                camera.distance *= ratio / moved.ratio;
                camera.target -= moved.pan * (1. - part);
            }
            moved.ratio = ratio;
            moved.pan *= part;
        }
        for (_, camera) in cameras.iter_mut().filter(|(k, c)| follows(k, c)) {
            camera.follow(&moved);
        }
        *clock += 1;
        if let Some(lock) = cameras.get_mut(&key).and_then(|c| c.lock.as_mut()) {
            lock.navigated = *clock;
        }
    }
    any
}

impl Operandi {
    /// The other locked views' cameras, the last navigated first.
    fn locked_cameras(&self, except: u32) -> Vec<Camera> {
        let mut locked: Vec<Camera> = self
            .cameras
            .iter()
            .filter(|(k, c)| **k != except && c.lock.is_some() && c.can_lock())
            .map(|(_, c)| c.clone())
            .collect();
        locked.sort_by_key(|c| std::cmp::Reverse(c.lock_order()));
        locked
    }

    /// Lock or unlock the view being drawn (the active one otherwise);
    /// `jump` first matches it to the views already locked (LV-04..06).
    fn set_view_lock(&mut self, on: bool, jump: bool) {
        if on == self.camera.lock.is_some() {
            return;
        }
        if !on {
            self.camera.lock = None;
            self.status = "View unlocked".into();
            return;
        }
        let height = f64::from(self.viewport_rect.height());
        if jump {
            // `camera` is the active view's, except while another draws.
            let own = if self.view_passive {
                self.drawing_view
            } else {
                self.active_view
            };
            let others = self.locked_cameras(own);
            self.camera.jump_to(&others, height);
        }
        self.corner.lock_clock += 1;
        self.camera.lock = Some(ViewLock {
            // A view that hasn't drawn has no height yet.
            seen: (height > 1.).then(|| Seen::of(&self.camera, height)),
            navigated: 0,
            locked: self.corner.lock_clock,
        });
        self.status = "View locked: it zooms and pans with the other locked views".into();
    }

    /// `operandi.view3d.lockFlatView [value] [jump]` (LV-08).
    pub(crate) fn lock_flat_view_command(&mut self, rest: &str) {
        let usage = || format!("Use {COMMAND} [value:true|false] [jump:true|false]");
        let (mut on, mut jump) = (None, None);
        for word in rest.split_whitespace() {
            let (name, value) = command_line::named(word);
            let value = match value.to_ascii_lowercase().as_str() {
                "1" | "true" | "on" => true,
                "0" | "false" | "off" => false,
                _ => {
                    self.status = usage();
                    return;
                }
            };
            let slot = match name.map(str::to_ascii_lowercase).as_deref() {
                Some("value") => &mut on,
                Some("jump") => &mut jump,
                None if on.is_none() => &mut on,
                None => &mut jump,
                Some(_) => {
                    self.status = usage();
                    return;
                }
            };
            *slot = Some(value);
        }
        if !self.camera.can_lock() {
            self.status = NOT_FLAT.into();
            return;
        }
        let on = on.unwrap_or(self.camera.lock.is_none());
        self.set_view_lock(on, jump.unwrap_or(true));
    }

    /// The command's `?` answer: lit while locked, greyed where a view
    /// can't be (UIC-223).
    pub(crate) fn view_lock_state(&self) -> CommandState {
        if self.camera.can_lock() {
            CommandState::lit(self.camera.lock.is_some())
        } else {
            CommandState::unless(Some(NOT_FLAT))
        }
    }

    /// The lock button's click (LV-04..06): runs the command (UIC-165).
    pub(crate) fn click_view_lock(&mut self, keep_place: bool) {
        let line = match (self.camera.lock.is_some(), keep_place) {
            (true, _) => format!("{COMMAND} false"),
            (false, false) => format!("{COMMAND} true"),
            (false, true) => format!("{COMMAND} true jump:false"),
        };
        self.execute(&line);
    }

    /// Keep the drawing view's world scale when its pane is resized, if
    /// it's locked (LV-30), and after Maximise or Restore whether it is or
    /// not (`resized_from`: the height before).
    pub(crate) fn keep_locked_scale(&mut self, height: f32, resized_from: Option<f32>) {
        let height = f64::from(height);
        if height <= 1. {
            return;
        }
        let before = resized_from
            .map(f64::from)
            .or_else(|| self.camera.locked_height_before(height));
        let mut scaled = 1.;
        if !self.camera.looks_through()
            && let Some(before) = before
            && before > 1.
        {
            let distance = (self.camera.distance * height / before)
                .min(MAX_DISTANCE.max(self.camera.distance));
            scaled = distance / self.camera.distance;
            self.camera.distance = distance;
        }
        self.camera.note_locked_height(height, scaled);
    }

    /// Once every view has drawn: the locked views follow the ones that
    /// moved (LV-10..16), a view switched to another flat type jumps to
    /// match, and one switched to any other type unlocks (LV-32).
    pub(crate) fn follow_locked_views(&mut self, ctx: &Context) {
        if self.cameras.values().all(|c| c.lock.is_none()) {
            return;
        }
        let mut moved = false;
        let keys: Vec<u32> = self.cameras.keys().copied().collect();
        for key in keys {
            let camera = &self.cameras[&key];
            let Some(lock) = camera.lock else { continue };
            let flat = camera.can_lock();
            let switched = lock.seen.is_some_and(|s| s.view != camera.view);
            if flat && !switched {
                continue;
            }
            let others = self.locked_cameras(key);
            if let Some(camera) = self.cameras.get_mut(&key) {
                if flat {
                    camera.jump_to(&others, lock.seen.map_or(0., |s| s.height));
                    camera.note_seen();
                } else {
                    camera.lock = None;
                }
            }
            moved = true;
        }
        moved |= follow_all(&mut self.cameras, &mut self.corner.lock_clock);
        for camera in self.cameras.values_mut() {
            camera.note_seen();
        }
        if let Some(camera) = self.cameras.get(&self.active_view) {
            self.camera = camera.clone();
        }
        if moved {
            // The views that followed had already drawn this frame.
            ctx.request_repaint();
        }
    }
}
