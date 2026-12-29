//! Water for particles: the floating forces (water_float.rs) lift and
//! carry particles too, and a Water Crests emitter
//! ([`crate::particles::EmitterSource::Water`]) gives off spray and foam
//! where the sea foams (breaking crests).
//!
//! A particle is a ball of its system's radius and mass: the part of it
//! under the surface is lifted by the weight of the water it pushes aside
//! and pulled towards the water's own motion, lighter particles faster,
//! as floating bodies are. Foam lighter than water stays on top and
//! drifts; spray falls back and settles. Particles read the sea as the
//! viewport shows it (the scene's time; in slow motion its water moves
//! faster) but not the wake of floating bodies, nor another solver's
//! water surface.
use std::sync::{Arc, Mutex};

use crate::ocean::{Ocean, OceanTile};
use crate::particles::{ParticleFrame, ParticleSystemDesc, ParticleSystemId};
use crate::setup::{SimSetup, Vec3};
use crate::solver_world::WorldDesc;
use crate::water_float::{FLOAT_KIND, FloatDesc, WaterRef};
use crate::water_surface::{FlatWater, WaterSample, WaterSpan, WaterSurface};

/// One water particles read: flat water or a sea, through each frame.
pub struct Sea {
    water: WaterRef,
    ocean: Option<Ocean>,
    /// Scene seconds per frame: the sea keeps the scene's time.
    frame_seconds: f64,
    /// The last two tiles drawn, by their time: a frame's end is the next
    /// one's start, and every substep of a frame reads the same two.
    tiles: Mutex<Vec<(f32, Arc<OceanTile>)>>,
}

impl Sea {
    /// `None` for water particles can't read (another solver's surface).
    pub fn new(water: &WaterRef, setup: &SimSetup) -> crate::Result<Option<Sea>> {
        let ocean = match water {
            WaterRef::Ocean(o) => Some(Ocean::new(o)?),
            WaterRef::Flat { .. } => None,
            WaterRef::Surface { .. } => return Ok(None),
        };
        Ok(Some(Sea {
            water: water.clone(),
            ocean,
            frame_seconds: setup.settings.frame_rate.frame_seconds(),
            tiles: Mutex::new(Vec::new()),
        }))
    }

    /// The water through the step into `frame`; `speed` is how much
    /// faster than real its water moves (1 / the solver's Time Scale).
    pub fn span(&self, frame: i32, speed: f32) -> WaterSpan {
        let Some(ocean) = &self.ocean else {
            let (height, velocity) = match &self.water {
                WaterRef::Flat { height, velocity } => (*height, *velocity),
                _ => (0.0, [0.0; 3]),
            };
            return WaterSpan::still(Arc::new(FlatWater { height, velocity }));
        };
        let at = |f: i32| (f64::from(f) * self.frame_seconds) as f32;
        let start = crate::water_float_world::sped(self.tile(ocean, at(frame - 1)), speed);
        let end = crate::water_float_world::sped(self.tile(ocean, at(frame)), speed);
        WaterSpan { start, end }
    }

    fn tile(&self, ocean: &Ocean, time: f32) -> Arc<dyn WaterSurface> {
        let mut tiles = match self.tiles.lock() {
            Ok(t) => t,
            Err(poisoned) => poisoned.into_inner(),
        };
        if let Some((_, tile)) = tiles.iter().find(|(t, _)| *t == time) {
            return tile.clone();
        }
        let tile = Arc::new(ocean.tile_at(time));
        if tiles.len() >= 2 {
            tiles.remove(0);
        }
        tiles.push((time, tile.clone()));
        tile
    }
}

/// One floating force as particles feel it.
struct Float {
    sea: Sea,
    /// Only these systems; every one when unset.
    systems: Option<Vec<ParticleSystemId>>,
    density: f32,
    drag: f32,
    strength: f32,
}

/// Every floating force of a setup that reaches particles.
#[derive(Default)]
pub(crate) struct Floats(Vec<Float>);

impl Floats {
    /// The setup's floating forces (its worlds of [`FLOAT_KIND`]).
    pub fn new(setup: &SimSetup) -> crate::Result<Floats> {
        let mut out = Vec::new();
        for w in setup.worlds.iter().filter(|w| w.kind == FLOAT_KIND) {
            let desc: FloatDesc = WorldDesc::read(w)?;
            let Some(sea) = Sea::new(&desc.water, setup)? else {
                continue;
            };
            let systems = match (&desc.bodies, &desc.systems) {
                (None, _) => None,
                (Some(_), s) => Some(s.clone().unwrap_or_default()),
            };
            out.push(Float {
                sea,
                systems,
                density: desc.density,
                drag: desc.drag,
                strength: desc.strength,
            });
        }
        Ok(Floats(out))
    }

    /// Whether any floating force reaches `system`.
    pub fn reaches(&self, system: ParticleSystemId) -> bool {
        self.0.iter().any(|f| f.reaches(system))
    }

    /// Lifts and carries the particles of `s` for a substep of `h`
    /// seconds ending `t` through the step into `frame`; `gravity` is the
    /// solver's, `speed` how much faster than real the water moves.
    pub fn push(
        &self,
        s: &ParticleSystemDesc,
        p: &mut ParticleFrame,
        (frame, t, h): (i32, f32, f32),
        (gravity, speed): (Vec3, f32),
    ) {
        for f in self.0.iter().filter(|f| f.reaches(s.id)) {
            let span = f.sea.span(frame, speed);
            for i in 0..p.len() {
                let x = p.positions[i];
                let Some(water) = span.sample(x[0], x[2], t) else {
                    continue;
                };
                let radius = (s.radius * p.scales[i]).max(f32::EPSILON);
                let mass = s.mass * p.scales[i].powi(3);
                p.velocities[i] =
                    f.carried(p.velocities[i], x[1], &water, (radius, mass), h, gravity);
            }
        }
    }
}

impl Float {
    fn reaches(&self, system: ParticleSystemId) -> bool {
        self.systems.as_ref().is_none_or(|s| s.contains(&system))
    }

    /// A particle's velocity after a substep in the water: lifted by the
    /// water it holds down, taken towards the water's own velocity.
    fn carried(
        &self,
        v: Vec3,
        y: f32,
        water: &WaterSample,
        (radius, mass): (f32, f32),
        h: f32,
        gravity: Vec3,
    ) -> Vec3 {
        let wet = under(water.height - y, radius);
        if wet <= 0.0 || mass <= 0.0 {
            return v;
        }
        let volume = 4.0 / 3.0 * std::f32::consts::PI * radius.powi(3);
        // Water mass held down per particle mass: lift per gravity and
        // how much faster than a body as dense as water it follows.
        let held = self.density * volume * wet / mass;
        let lift = held * self.strength * h;
        let follow = 1.0 - (-self.drag * held * h).exp();
        std::array::from_fn(|k| {
            let v = v[k] - gravity[k] * lift;
            v + (water.velocity[k] - v) * follow
        })
    }
}

/// How much of a ball of `radius` whose centre is `depth` under the
/// surface is under water, by volume (0 to 1).
fn under(depth: f32, radius: f32) -> f32 {
    let s = ((depth + radius) / (2.0 * radius)).clamp(0.0, 1.0);
    // A spherical cap's share of the ball: s²(3 − 2s).
    s * s * (3.0 - 2.0 * s)
}

/// How strongly the water at a point emits crest particles: none below
/// `threshold` foam, all at full foam.
pub(crate) fn crest(water: &WaterSample, threshold: f32) -> f32 {
    let room = (1.0 - threshold).max(f32::EPSILON);
    ((water.foam - threshold) / room).clamp(0.0, 1.0)
}
