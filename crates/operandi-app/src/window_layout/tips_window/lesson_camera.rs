//! The camera comes to a step's spot when it can't be seen (UIC-334): it is
//! outside the view, hidden behind the mesh, tiny, or under the lesson's own
//! window. After the step the view goes back to where the person had it. As
//! soon as they move it themselves it is theirs, and stays put.
//!
//! Only steps with a `mark` do this, and never a view through a camera or a
//! light, which would move that item.
use super::lesson_play::Playing;
use super::ui::{LESSON_AT, LESSON_SIZE};
use crate::camera::ViewPose;
use crate::window_layout::ghost_pointer::ease;
use crate::window_layout::lesson_mark::Mark;
use crate::*;

/// How long the way there or back takes (seconds).
pub(super) const WAY: f64 = 0.6;
/// A polygon or an item smaller than this on the screen is hard to see.
const TINY: f32 = 24.;
/// How much of the view's height a spot takes up once the camera came in,
/// and at most.
const GOOD: f64 = 0.2;
const MOST: f64 = 0.6;
/// Nearer to the view's edge than this counts as outside.
const EDGE: f32 = 24.;
/// A polygon turned away more than this is as good as hidden (the cosine).
const TURNED: f64 = 0.15;
/// A surface this near the spot, as a share of the way to it, is the spot's.
const OWN: f64 = 0.998;
/// The turns tried when something is in the way, and the heights to look from
/// besides the one now, in degrees.
const TURNS: [f64; 8] = [0., 45., -45., 90., -90., 135., -135., 180.];
const HEIGHTS: [f64; 4] = [28., 63., -28., -63.];

/// The view while the camera is away from where the person had it.
pub(super) struct Away {
    /// The person's own view, and the step this is for.
    home: ViewPose,
    step: usize,
    /// The way it is on, and since when.
    from: ViewPose,
    to: ViewPose,
    since: f64,
    /// Where it was put last: anywhere else, the person moved it.
    put: ViewPose,
}

/// A spot in the scene: its middle, how far it reaches and the way it faces.
struct Place {
    middle: DVec3,
    reach: f64,
    faces: Option<DVec3>,
    /// On top of everything, as a handle is.
    on_top: bool,
}

fn between(a: ViewPose, b: ViewPose, t: f64) -> ViewPose {
    let t = ease(t) as f64;
    let mix = |a: f64, b: f64| a + (b - a) * t;
    ViewPose {
        target: a.target.lerp(b.target, t),
        // Even to the eye, near or far.
        distance: a.distance * (b.distance / a.distance).powf(t),
        yaw: mix(a.yaw, b.yaw),
        pitch: mix(a.pitch, b.pitch),
        ..b
    }
}

impl Operandi {
    /// Moves the camera so the step's spot shows, if it doesn't. Gives how
    /// long that takes.
    pub(super) fn look_at_step(&mut self, ctx: &Context, on: &mut Playing, step: usize) -> f64 {
        let mark = on.lesson().steps[step].mark.clone();
        let now = ctx.input(|i| i.time);
        let here = self.camera.pose();
        let Some(goal) = mark.and_then(|mark| self.view_of(&mark)) else {
            // What shows from here shows; the way back can wait.
            if let Some(away) = &mut on.away
                && on.lesson.steps[step].mark.is_some()
            {
                away.step = step;
            }
            return 0.;
        };
        let home = on.away.as_ref().filter(|away| away.put == here);
        on.away = Some(Away {
            home: home.map_or(here, |away| away.home),
            step,
            from: here,
            to: goal,
            since: now,
            put: here,
        });
        ctx.request_repaint();
        WAY
    }

    /// Each frame of a lesson: the next bit of the way, or the way back once
    /// another step is on.
    pub(super) fn camera_frame(&mut self, ctx: &Context, on: &mut Playing) {
        let now = ctx.input(|i| i.time);
        let here = self.camera.pose();
        let step = on.step();
        let Some(away) = &mut on.away else {
            return;
        };
        if away.put != here || self.navigation.is_some() {
            on.away = None;
            return;
        }
        if away.step != step && away.to != away.home {
            (away.from, away.to, away.since) = (here, away.home, now);
        }
        let t = (now - away.since) / WAY;
        let pose = if t < 1. {
            between(away.from, away.to, t)
        } else {
            away.to
        };
        away.put = pose;
        if t < 1. {
            ctx.request_repaint();
        } else if away.to == away.home {
            on.away = None;
        }
        if pose != here {
            self.camera.restore_pose(pose);
        }
    }

    /// The view that shows `mark`; `None` when this one does, or none would.
    fn view_of(&self, mark: &Mark) -> Option<ViewPose> {
        let r = self.viewport_rect;
        if self.camera.looks_through() || !r.is_positive() {
            return None;
        }
        let place = self.place_of_mark(mark)?;
        let camera = &self.camera;
        let shows = self.spot_shows(mark, r);
        if shows && self.in_sight(&place, camera) {
            return None;
        }
        let mut goal = camera.clone();
        goal.target = place.middle;
        // The share of the view's height it takes up at this distance.
        let share = 2. * place.reach * goal.lens / goal.distance;
        if place.reach > 0. && !(GOOD / 2. ..=MOST).contains(&share) {
            goal.distance *= share / GOOD;
        }
        if !self.in_sight(&place, &goal) && !goal.view.is_flat() {
            let (yaw, pitch) = (goal.yaw, goal.pitch);
            let mut ways: Vec<(f64, f64)> = TURNS
                .iter()
                .flat_map(|turn| {
                    let heights = HEIGHTS.iter().map(|height| height - pitch.to_degrees());
                    heights.chain([0.]).map(|tilt| (*turn, tilt))
                })
                .collect();
            // The smallest turn that does.
            ways.sort_by(|a, b| a.0.hypot(a.1).total_cmp(&b.0.hypot(b.1)));
            let seen = ways.into_iter().find(|(turn, tilt)| {
                goal.yaw = yaw + turn.to_radians();
                goal.pitch = pitch + tilt.to_radians();
                self.in_sight(&place, &goal)
            });
            if seen.is_none() {
                (goal.yaw, goal.pitch) = (yaw, pitch);
            }
        }
        // Going there is no use when it would be as hidden from there.
        (!shows || self.in_sight(&place, &goal)).then(|| goal.pose())
    }

    /// Whether the spot is in the view and large enough, whatever is in
    /// front of it.
    fn spot_shows(&self, mark: &Mark, r: Rect) -> bool {
        let Some(spot) = self.mark_spot(mark, r).map(|spot| spot.bounds()) else {
            return false;
        };
        let window = Rect::from_min_size(r.min + LESSON_AT, LESSON_SIZE);
        let covered = self.tips.open.is_some() && window.contains(spot.center());
        let sized = matches!(mark, Mark::Polygon(_) | Mark::Item(_));
        r.shrink(EDGE).contains(spot.center())
            && !covered
            && (!sized || spot.size().max_elem() >= TINY)
    }

    /// Whether nothing is between `camera` and the place.
    fn in_sight(&self, place: &Place, camera: &Camera) -> bool {
        if place.on_top {
            return true;
        }
        let (eye, _, _, forward) = camera.basis();
        let eye = if camera.view == View::Perspective {
            eye
        } else {
            let depth = (place.middle - eye).dot(forward).max(0.) + camera.distance;
            place.middle - forward * depth
        };
        let toward = (eye - place.middle).normalize_or_zero();
        if place.faces.is_some_and(|way| way.dot(toward) < TURNED) {
            return false;
        }
        let hits = self.pick_surface().segment_hits(eye, place.middle);
        hits.iter().all(|(_, _, along)| *along > OWN)
    }

    fn place_of_mark(&self, mark: &Mark) -> Option<Place> {
        let scene = &self.editor.scene;
        let item = match mark {
            Mark::Item(name) => scene.items.iter().find(|item| item.name == *name)?,
            _ => scene.active()?,
        };
        let world = scene.world_matrix(item.id).ok()?;
        let vertices = &item.mesh.vertices;
        let points: Vec<DVec3> = match mark {
            Mark::Polygon(i) => {
                let corners = item.mesh.faces.get(*i as usize)?.vertices.iter();
                corners.map(|&v| vertices[v as usize]).collect()
            }
            Mark::Edge(ends) => {
                let end = |v: &u32| vertices.get(*v as usize).copied();
                ends.iter().map(end).collect::<Option<_>>()?
            }
            Mark::Point(v) => vec![*vertices.get(*v as usize)?],
            Mark::Item(_) if vertices.is_empty() => vec![DVec3::ZERO],
            // A handle is on or near the mesh it works on.
            Mark::Item(_) | Mark::Handle(_) => vertices.clone(),
        };
        let points: Vec<DVec3> = points.iter().map(|p| world.transform_point3(*p)).collect();
        let first = *points.first()?;
        let (least, most) = points
            .iter()
            .fold((first, first), |(a, b), p| (a.min(*p), b.max(*p)));
        let polygon = matches!(mark, Mark::Polygon(_));
        let sized = polygon || matches!(mark, Mark::Item(_) | Mark::Handle(_));
        Some(Place {
            middle: (least + most) / 2.,
            reach: if sized {
                (most - least).length() / 2.
            } else {
                0.
            },
            faces: polygon.then(|| {
                let turn = |i: usize| points[i].cross(points[(i + 1) % points.len()]);
                let sum: DVec3 = (0..points.len()).map(turn).sum();
                sum.normalize_or_zero()
            }),
            on_top: matches!(mark, Mark::Item(_) | Mark::Handle(_)),
        })
    }
}
