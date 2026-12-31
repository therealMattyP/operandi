//! Displacement in render snapshots. Cycles splits and moves a displaced
//! surface itself; the kits' renderers get finished triangles, so it is
//! done here for them (`operandi_core::displaced_mesh`), as finely as
//! Settings ▸ Geometry asks for (dicing.rs).
use super::RenderMesh;
use super::{Settings, View};
use crate::dicing::Dicing;
use glam::{DMat4, DVec3, Vec3};
use operandi_core::Scene;
use operandi_core::displaced_mesh::{self as displaced, CornerMesh, Dice, HeightPictures, Heights};
use operandi_core::shader_eval::Expr;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// Triangles all of a final render's displaced surfaces may add up to.
/// One takes about 80 bytes of a snapshot, so this is some 320 MB; at a
/// pixel each it covers a 1080p picture twice over.
const FINAL_TRIANGLES: f64 = 4e6;
/// The same for a live view, which is sent again at every edit.
const LIVE_TRIANGLES: f64 = 4e5;
/// A live view splits to about this many pixels, however fine the Dicing
/// Rate is.
const LIVE_RATE: f64 = 2.0;
/// What the estimate may be out by before a budget counts as broken.
const SLACK: f64 = 1.25;

/// What displacing a snapshot's meshes needs from the scene.
#[derive(Clone, Debug)]
pub(super) struct Displacement {
    dicing: Dicing,
    view: View,
    size: [u32; 2],
    /// Split for a live view: as if each mesh filled the picture, so that
    /// moving the camera doesn't change the triangles.
    live: bool,
    pictures: HeightPictures,
}

/// How far `m`'s surface moves; `None` when it doesn't.
pub(super) fn height(m: &RenderMesh) -> Option<&Expr> {
    m.principled.as_ref()?.displacement.as_ref()
}

/// Whether copies of `m` keep the same shape once displaced.
pub(super) fn copies_alike(m: &RenderMesh) -> bool {
    height(m).is_none_or(displaced::same_on_every_copy)
}

impl Displacement {
    /// Reads the pictures the heights of `meshes` need. What can't be
    /// carried goes in `notes`.
    pub(super) fn new(
        scene: &Scene,
        meshes: &[RenderMesh],
        settings: &Settings,
        notes: &mut Vec<String>,
    ) -> Self {
        let mut heights: Vec<&Expr> = Vec::new();
        let mut partly: Vec<&str> = Vec::new();
        for m in meshes {
            let Some(h) = height(m) else { continue };
            if heights.contains(&h) {
                continue;
            }
            heights.push(h);
            if displaced::needs_a_renderer(h) {
                partly.push(&m.material_name);
            }
        }
        let (pictures, unread) = HeightPictures::load(&scene.images, heights);
        if !unread.is_empty() {
            notes.push(format!(
                "Displacement pictures that couldn't be read: {}",
                unread.join(", ")
            ));
        }
        if !partly.is_empty() {
            notes.push(format!(
                "Displacement that depends on the view or on nearby surfaces is only partly \
                 carried: {}",
                partly.join(", ")
            ));
        }
        Self {
            dicing: settings.dicing,
            view: settings.dicing.view.unwrap_or(settings.view),
            size: [settings.width, settings.height],
            live: false,
            pictures,
        }
    }

    pub(super) fn for_live_view(&mut self) {
        self.live = true;
    }

    /// The displaced meshes among `sources` (a mesh and the places of its
    /// copies), by their place in that list.
    pub(super) fn apply(
        &self,
        sources: &[(&RenderMesh, Vec<DMat4>)],
        notes: &mut Vec<String>,
    ) -> BTreeMap<usize, RenderMesh> {
        let jobs: Vec<Job> = sources
            .iter()
            .enumerate()
            .filter_map(|(at, (m, places))| {
                Some(Job {
                    at,
                    mesh: m,
                    height: height(m)?,
                    source: corner_mesh(m),
                    size: self.sizes(m, places),
                    world: places.first().copied().unwrap_or(DMat4::IDENTITY),
                })
            })
            .collect();
        let (wanted, budget) = if self.live {
            (f64::from(self.dicing.rate).max(LIVE_RATE), LIVE_TRIANGLES)
        } else {
            (f64::from(self.dicing.rate), FINAL_TRIANGLES)
        };
        let rate = self.rate_within(budget, wanted, &jobs);
        if rate > wanted && !self.live {
            notes.push(format!(
                "Displaced surfaces were cut into pieces of about {rate:.1} pixels instead of \
                 {wanted:.1}, to fit in memory"
            ));
        }
        let mut kept = Kept::take();
        let done = jobs
            .into_iter()
            .filter_map(|job| {
                let at = job.at;
                let mesh = self.displace(&job, rate, &mut kept)?;
                Some((at, with_corners(job.mesh, &mesh)))
            })
            .collect();
        kept.put_back(self.live);
        done
    }

    /// The finest rate from `wanted` up that keeps `jobs` within `budget`
    /// triangles together.
    fn rate_within(&self, budget: f64, wanted: f64, jobs: &[Job]) -> f64 {
        let total = |rate: f64| -> f64 {
            jobs.iter()
                .map(|j| displaced::estimate(&j.source, &self.dice(&j.size, rate)))
                .sum()
        };
        let undivided: f64 = jobs.iter().map(|j| j.source.triangles.len() as f64).sum();
        // A mesh that is already finer than the budget isn't split.
        let budget = budget.max(undivided * SLACK);
        let mut rate = wanted;
        loop {
            let made = total(rate);
            if made <= budget * SLACK {
                return rate;
            }
            // Triangles go with the rate squared; at least a small step.
            rate *= (made / budget).sqrt().max(1.1);
        }
    }

    fn dice<'a>(&self, size: &'a EdgeSize, rate: f64) -> Dice<'a> {
        Dice {
            size: size.as_ref(),
            rate,
            max_level: self.dicing.max_level,
        }
    }

    fn displace(&self, job: &Job, rate: f64, kept: &mut Kept) -> Option<Arc<CornerMesh>> {
        let key = Key {
            source: job.source.clone(),
            height: job.height.clone(),
            rate,
            size: self.size,
            world: (!displaced::same_on_every_copy(job.height)).then_some(job.world),
            pictures: self.pictures.clone(),
        };
        if self.live
            && let Some(mesh) = kept.find(&key)
        {
            return Some(mesh);
        }
        let heights = Heights {
            height: job.height,
            pictures: &self.pictures,
            attributes: job.mesh.shader.as_ref().map_or(&[], |s| &s.attributes),
            world: job.world,
        };
        // A mesh with bad triangles goes on as it is; the hand-off
        // reports it.
        let dice = self.dice(&job.size, rate);
        let mesh = Arc::new(displaced::displace(&job.source, &dice, &heights).ok()?);
        if self.live {
            kept.now.push((key, mesh.clone()));
        }
        Some(mesh)
    }

    /// How long edges of `m` are in the picture.
    fn sizes(&self, m: &RenderMesh, places: &[DMat4]) -> EdgeSize {
        let points = || m.positions.iter().map(|&p| Vec3::from_array(p).as_dvec3());
        let low = points().fold(DVec3::INFINITY, DVec3::min);
        let high = points().fold(DVec3::NEG_INFINITY, DVec3::max);
        let height = f64::from(self.size[1]);
        if self.live {
            let across = low.distance(high).max(f64::MIN_POSITIVE);
            return Box::new(move |a, b| a.distance(b) / across * height);
        }
        // Copies share their triangles: the one that looks biggest decides.
        let picture = PictureSize::new(&self.view, self.size, self.dicing.offscreen_scale);
        let place = places
            .iter()
            .copied()
            .max_by(|a, b| {
                let seen =
                    |p: &DMat4| picture.edge(p.transform_point3(low), p.transform_point3(high));
                seen(a).total_cmp(&seen(b))
            })
            .unwrap_or(DMat4::IDENTITY);
        Box::new(move |a, b| picture.edge(place.transform_point3(a), place.transform_point3(b)))
    }
}

/// An edge's length in pixels from its ends in the mesh's own space.
type EdgeSize = Box<dyn Fn(DVec3, DVec3) -> f64 + Sync>;

/// One displaced mesh of a snapshot.
struct Job<'a> {
    at: usize,
    mesh: &'a RenderMesh,
    height: &'a Expr,
    source: CornerMesh,
    size: EdgeSize,
    world: DMat4,
}

/// Lengths in the world as seen in the picture.
#[derive(Clone, Copy)]
struct PictureSize {
    view: View,
    /// Pixels a metre covers one metre away (for an orthographic camera:
    /// anywhere).
    pixels: f64,
    /// Half the picture's width and height one metre away (orthographic:
    /// in metres).
    half: [f64; 2],
    offscreen_scale: f64,
}

impl PictureSize {
    fn new(view: &View, [width, height]: [u32; 2], offscreen_scale: f32) -> Self {
        let (w, h) = (f64::from(width), f64::from(height.max(1)));
        let half_h = view.orthographic.unwrap_or(view.half_height_tan).max(1e-9);
        let pixels = match view.panorama {
            Some(_) => w / std::f64::consts::TAU,
            None => h * 0.5 / half_h,
        };
        Self {
            view: *view,
            pixels,
            half: [half_h * w / h, half_h],
            offscreen_scale: f64::from(offscreen_scale).max(1.0),
        }
    }

    fn edge(&self, a: DVec3, b: DVec3) -> f64 {
        let length = a.distance(b);
        let to = (a + b) * 0.5 - self.view.position;
        let away = match self.view.orthographic {
            Some(_) => 1.0,
            None => to.length().max(self.view.clip.0).max(1e-6),
        };
        let pixels = length * self.pixels / away;
        if self.out_of_sight(to, length) {
            pixels / self.offscreen_scale
        } else {
            pixels
        }
    }

    /// Whether everything within `reach` of `to` (from the camera) is
    /// outside the picture.
    fn out_of_sight(&self, to: DVec3, reach: f64) -> bool {
        if self.view.panorama.is_some() {
            return false;
        }
        let depth = to.dot(self.view.forward);
        if depth < -reach {
            return true;
        }
        let scale = match self.view.orthographic {
            Some(_) => 1.0,
            None => depth.max(0.0),
        };
        [self.view.right, self.view.up]
            .iter()
            .zip(self.half)
            .zip(self.view.shift)
            .any(|((axis, half), shift)| {
                // The film offset moves the picture either way.
                to.dot(*axis).abs() - reach > half * (1.0 + shift.abs()) * scale + reach
            })
    }
}

/// What a displaced mesh was made from.
#[derive(Clone, PartialEq)]
struct Key {
    source: CornerMesh,
    height: Expr,
    rate: f64,
    size: [u32; 2],
    /// Where it is, when that changes its shape.
    world: Option<DMat4>,
    pictures: HeightPictures,
}

type KeptMesh = (Key, Arc<CornerMesh>);

/// The live view's displaced meshes: an edit elsewhere in the scene
/// builds a new snapshot, and these don't change with it.
static KEPT: Mutex<Vec<KeptMesh>> = Mutex::new(Vec::new());

struct Kept {
    before: Vec<KeptMesh>,
    now: Vec<KeptMesh>,
}

impl Kept {
    fn take() -> Self {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        Self {
            before: std::mem::take(&mut *kept),
            now: Vec::new(),
        }
    }

    fn find(&mut self, key: &Key) -> Option<Arc<CornerMesh>> {
        if let Some((_, mesh)) = self.now.iter().find(|(k, _)| k == key) {
            return Some(mesh.clone());
        }
        let at = self.before.iter().position(|(k, _)| k == key)?;
        let found = self.before.swap_remove(at);
        let mesh = found.1.clone();
        self.now.push(found);
        Some(mesh)
    }

    /// Keeps what this snapshot used; a final render leaves the live
    /// view's as they were.
    fn put_back(self, live: bool) {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        *kept = if live { self.now } else { self.before };
    }
}

fn corner_mesh(m: &RenderMesh) -> CornerMesh {
    CornerMesh {
        positions: m.positions.to_owned_value(),
        triangles: m.triangles.to_owned_value(),
        smooth: m.smooth.to_owned_value(),
        normals: m.normals.to_owned_value(),
        uvs: m.uvs.to_owned_value(),
        attributes: m.attributes.to_owned_value(),
    }
}

/// `m` with the displaced triangles `d`.
fn with_corners(m: &RenderMesh, d: &CornerMesh) -> RenderMesh {
    RenderMesh {
        positions: d.positions.clone().into(),
        triangles: d.triangles.clone().into(),
        smooth: d.smooth.clone().into(),
        normals: d.normals.clone().into(),
        uvs: d.uvs.clone().into(),
        attributes: d.attributes.clone().into(),
        shader: m.shader.clone(),
        light_set: m.light_set,
        transform: m.transform,
        name: m.name.clone(),
        segment_color: m.segment_color,
        item_id: m.item_id,
        ..Default::default()
    }
}
