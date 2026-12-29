//! The floating world (water_float.rs) on the common solver interface:
//! made from its description by the registry, it gives the rigid solver
//! its floating push every frame and keeps no state but the water surface
//! another world left (for [`WaterRef::Surface`]).

use std::sync::Arc;

use crate::abort::Abort;
use crate::clock::Clock;
use crate::error::Result;
use crate::hooks::StepHook;
use crate::ocean::{Ocean, OceanTile};
use crate::setup::{BodyKind, SimSetup, Vec3};
use crate::shape_cache::ShapeCache;
use crate::solver_world::{
    Coupling, Grid, SolverWorld, WATER_DEPTH, WATER_HEIGHT, WorldDesc, WorldFrame, WorldStep,
};
use crate::water_float::{FLOAT_KIND, FloatBody, FloatDesc, FloatField, WaterRef};
use crate::water_surface::{FlatWater, WaterSample, WaterSpan, WaterSurface};
use crate::water_wake::{WAKE, Wake};

pub(crate) struct FloatWorld {
    id: u64,
    field: FloatField,
    water: WaterRef,
    ocean: Option<Ocean>,
    clock: Clock,
    /// Real seconds per frame: the sea keeps the scene's time, as the Ocean
    /// op shows it, also in slow motion (clock.rs: tracks stay in frames).
    frame_seconds: f64,
    /// The sea last made, and its time: a frame's end is the next one's
    /// start.
    last_tile: Option<(f32, Arc<OceanTile>)>,
    /// The surface another world gave at the end of the frame before.
    surface: Option<Grid>,
    /// The waves the bodies make, as the last frame left them.
    wake: Option<Arc<Wake>>,
}

/// The registry's maker (solver_registry.rs).
pub(crate) fn make(
    desc: &WorldDesc,
    setup: &SimSetup,
    _shapes: &mut ShapeCache,
) -> Result<Box<dyn SolverWorld>> {
    let float: FloatDesc = desc.read()?;
    float.validate(desc.id, |b| setup.bodies.iter().any(|d| d.id == b))?;
    let mut dynamic: Vec<_> = (setup.bodies.iter())
        .filter(|b| b.kind == BodyKind::Dynamic)
        .map(|b| b.id)
        .collect();
    dynamic.sort();
    let ocean = match &float.water {
        WaterRef::Ocean(o) => Some(Ocean::new(o)?),
        _ => None,
    };
    Ok(Box::new(FloatWorld {
        id: desc.id,
        field: FloatField::new(&float, &dynamic, &setup.colliders, setup.settings.gravity),
        water: float.water.clone(),
        ocean,
        clock: Clock::new(&setup.settings),
        frame_seconds: setup.settings.frame_rate.frame_seconds(),
        last_tile: None,
        surface: None,
        wake: float.wake.as_ref().map(|w| Arc::new(Wake::new(w))),
    }))
}

impl FloatWorld {
    fn tile(&mut self, time: f32) -> Option<Arc<dyn WaterSurface>> {
        let ocean = self.ocean.as_ref()?;
        if let Some((t, tile)) = &self.last_tile
            && *t == time
        {
            return Some(tile.clone());
        }
        let tile = Arc::new(ocean.tile_at(time));
        self.last_tile = Some((time, tile.clone()));
        Some(tile)
    }

    /// The water through the step into `frame`.
    fn span(&mut self, frame: i32) -> Option<WaterSpan> {
        match &self.water {
            WaterRef::Flat { height, velocity } => Some(WaterSpan::still(Arc::new(FlatWater {
                height: *height,
                velocity: *velocity,
            }))),
            WaterRef::Ocean(_) => {
                // The scene's time at the frame's start and end, so the
                // bodies meet the waves the viewport shows. In slow motion
                // the sea covers a frame's worth of waves in fewer
                // simulated seconds, so its water moves faster.
                let frame_seconds = self.frame_seconds;
                let scene_time = |f: i32| (f64::from(f) * frame_seconds) as f32;
                let speed = (1.0 / self.clock.scale(frame)) as f32;
                let start = sped(self.tile(scene_time(frame - 1))?, speed);
                let end = sped(self.tile(scene_time(frame))?, speed);
                Some(WaterSpan { start, end })
            }
            WaterRef::Surface { .. } => {
                let grid = self.surface.clone()?;
                Some(WaterSpan::still(Arc::new(GridWater(grid))))
            }
        }
    }

    /// The frame it gives: the surface it read and its wake, for a resume.
    fn frame(&self) -> WorldFrame {
        let wake = self.wake.as_ref().map(|w| w.grid().clone());
        WorldFrame {
            grids: self.surface.iter().cloned().chain(wake).collect(),
            ..WorldFrame::of(self)
        }
    }

    /// Steps the wake into `at.frame` from where the bodies are now; at
    /// the start, only notes what they hold down.
    fn step_wake(&mut self, at: &Coupling) {
        if self.wake.is_none() {
            return;
        }
        let Some(water) = self.span(at.frame).map(|s| s.end) else {
            return;
        };
        let bodies = self.bodies_now(at);
        let g = self.field.gravity();
        let gravity = (g[0] * g[0] + g[1] * g[1] + g[2] * g[2]).sqrt();
        let wake = Arc::make_mut(self.wake.as_mut().expect("checked"));
        let held = self.field.held(&bodies, water.as_ref(), wake);
        if at.seconds > 0.0 {
            wake.step(&held, at.seconds, gravity);
        } else {
            wake.set_held(&held);
        }
        wake.set_surface(water.as_ref());
    }

    /// The floating bodies where `at` has them, in id order.
    fn bodies_now(&self, at: &Coupling) -> Vec<FloatBody> {
        let mut out: Vec<FloatBody> = (at.now.bodies.iter())
            .filter_map(|b| {
                let com = self.field.local_com(b.id)?;
                let (origin, rotation) = (b.pose.position, b.pose.rotation);
                Some(FloatBody {
                    id: b.id,
                    origin,
                    rotation,
                    com: add(origin, crate::forces::rotate(rotation, com)),
                    linear: b.velocity.linear,
                    angular: b.velocity.angular,
                    mass: 0.0,
                })
            })
            .collect();
        out.sort_by_key(|b| b.id);
        out
    }

    /// Takes the water surface its world left in `now`.
    fn read_surface(&mut self, at: &Coupling) {
        let WaterRef::Surface { kind, id } = &self.water else {
            return;
        };
        self.surface = crate::solver_world::water_surfaces(at.now)
            .find(|(w, _)| &w.kind == kind && w.id == *id)
            .map(|(_, g)| g.clone());
    }
}

impl SolverWorld for FloatWorld {
    fn kind(&self) -> &'static str {
        FLOAT_KIND
    }

    fn id(&self) -> u64 {
        self.id
    }

    fn body_hook(&mut self, frame: i32, seconds: f32) -> Option<Arc<dyn StepHook>> {
        let span = self.span(frame);
        span.as_ref()?;
        self.field.set_water(span, seconds);
        Some(Arc::new(self.field.clone()))
    }

    fn start(&mut self, at: &Coupling) -> Result<WorldFrame> {
        self.read_surface(at);
        self.step_wake(at);
        Ok(self.frame())
    }

    fn step(&mut self, at: &Coupling, _abort: &Abort) -> Result<WorldStep> {
        self.read_surface(at);
        self.step_wake(at);
        Ok(WorldStep {
            frame: self.frame(),
            pushes: Vec::new(),
        })
    }

    fn resume(&mut self, from: &WorldFrame) -> Result<()> {
        let is_wake = |g: &&Grid| g.values.get(WAKE).is_some();
        self.surface = from.grids.iter().find(|g| !is_wake(g)).cloned();
        if let (Some(wake), Some(grid)) = (&mut self.wake, from.grids.iter().find(is_wake)) {
            Arc::make_mut(wake).resume(grid);
        }
        self.last_tile = None;
        Ok(())
    }
}

/// `surface` with its water's velocity times `speed` (1 leaves it as it
/// is): the sea in a slowed or sped-up simulation.
pub(crate) fn sped(surface: Arc<dyn WaterSurface>, speed: f32) -> Arc<dyn WaterSurface> {
    if speed == 1.0 {
        return surface;
    }
    Arc::new(Sped { surface, speed })
}

struct Sped {
    surface: Arc<dyn WaterSurface>,
    speed: f32,
}

impl WaterSurface for Sped {
    fn sample(&self, x: f32, z: f32) -> Option<WaterSample> {
        let mut s = self.surface.sample(x, z)?;
        s.velocity = s.velocity.map(|v| v * self.speed);
        Some(s)
    }
}

/// Another world's water surface grid read as a [`WaterSurface`]: its
/// height and depth per cell, the normal from the height's slope; the
/// water is taken as still.
struct GridWater(Grid);

impl WaterSurface for GridWater {
    fn sample(&self, x: f32, z: f32) -> Option<WaterSample> {
        let g = &self.0;
        let height = g.sample_xz(WATER_HEIGHT, x, z)?;
        let d = g.cell;
        let h = |x: f32, z: f32| g.sample_xz(WATER_HEIGHT, x, z).unwrap_or(height);
        let (sx, sz) = (
            (h(x + d, z) - h(x - d, z)) / (2.0 * d),
            (h(x, z + d) - h(x, z - d)) / (2.0 * d),
        );
        let len = (sx * sx + 1.0 + sz * sz).sqrt();
        Some(WaterSample {
            height,
            depth: g.sample_xz(WATER_DEPTH, x, z).unwrap_or(f32::INFINITY),
            normal: [-sx / len, 1.0 / len, -sz / len],
            velocity: [0.0; 3],
            foam: g.sample_xz("foam", x, z).unwrap_or(0.0),
        })
    }
}

fn add(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
