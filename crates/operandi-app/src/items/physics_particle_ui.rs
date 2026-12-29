//! Particles in the app (physics stage 4, app side): the Particles and
//! Particle Emitter tabs, the particle commands' answers (UIC-03), the
//! emitter's viewport glyph (its shape and an arrow along Y) and the
//! simulated particles drawn as dots.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Particles)`,
//! the same operations `operandi.physics.particles.set` and
//! `operandi.physics.emitter.set` run (UIC-225). Labels and defaults are
//! provisional (PHYS-Q13).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_items::solver_range;
use operandi_core::physics_particle_commands::ParticleCommand;
use operandi_core::physics_particles::{
    EmitterEdit, EmitterShape, MAX_ALIVE, MAX_PROTOTYPES, ParticleEmitter, ParticleSystem,
    SystemEdit,
};

use crate::camera_light_ui::{Mark, ring};
use crate::physics_force_ui::RowLights;

/// An item the emitter can link to (or `None`), with its shown name.
type ItemChoice = (Option<u64>, String);

/// The Properties tab of a Particles item.
pub(crate) const PARTICLES_TAB: &str = "Particles";
/// The Properties tab of a Particle Emitter.
pub(crate) const EMITTER_TAB: &str = "Particle Emitter";

/// Segments of a drawn ring.
const RING_SEGMENTS: usize = 32;
/// The most particles drawn as dots in one view; past it every n-th one.
const MAX_DOTS: usize = 50_000;

const COLLIDE_OFF: &str = "Switch Collide on first";
const SURFACE_ONLY: &str = "Only a Surface emitter emits from a mesh";
const EVENTS_ONLY: &str = "Only a Particle Hits or Deaths emitter follows another system";
const IMPACTS_ONLY: &str = "Only a Body Impacts emitter has a minimum";
const CRESTS_ONLY: &str = "Only a Water Crests emitter emits where the sea foams";
const ELEMENTS_ONLY: &str = "Only an Element Values emitter emits from elements";
/// Width of the Emit by Value field.
const VALUE_NAME_WIDTH: f32 = 120.;
const SIZE_OFF: &str = "A Point, Surface or event emitter has no size";

/// The particle commands' answers (UIC-03): greyed, with the reason, in a
/// build without physics. Particles can be added with nothing selected.
pub(crate) fn particle_answers(r: &mut crate::command_handlers::Commands) {
    use operandi_core::command_runtime::CommandState;
    fn state() -> CommandState {
        CommandState {
            unavailable: (!cfg!(feature = "physics"))
                .then(|| "This build of Operandi has no physics".to_owned()),
            on: false,
            title: None,
        }
    }
    r.answer("operandi.physics.particles.add", |_, _| state())
        .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    /// The Particles tab (UIC-100..124 rows).
    pub(crate) fn physics_particles_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.particles().cloned() else {
            return;
        };
        let solvers: Vec<(Option<u64>, String)> = std::iter::once((None, "First Solver".into()))
            .chain(
                self.editor
                    .scene
                    .dynamics_solvers()
                    .map(|s| (Some(s.id), s.name.clone())),
            )
            .collect();
        let mut next = old.clone();
        // UIC-112: each row that is a channel shows its key light
        // (physics/*_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Particles", false, |ui| {
            system_rows(ui, item.id, &mut next, &solvers, &light);
        });
        crate::form::rows::section(ui, "Collisions", false, |ui| {
            collision_rows(ui, &mut next, &light);
        });
        crate::form::rows::section(ui, "Display", false, |ui| {
            display_rows(ui, &mut next);
            super::physics_color_by_ui::rows(
                ui,
                egui::Id::new(("particles color by", item.id)),
                &mut next.color_by,
            );
        });
        let shown = self
            .editor
            .scene
            .particle_points
            .get(item.id)
            .map_or(0, |p| p.data.len());
        ui.weak(format!("{shown} particles at this frame"));
        if let Some(edit) = system_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Particles(
                ParticleCommand::EditSystem {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        if ui
            .button("Add Emitter")
            .on_hover_text("Add a point emitter feeding these particles")
            .clicked()
        {
            self.run_command_line(&format!("operandi.physics.emitter.add system:{}", item.id));
        }
        self.add_particle_surface_button(ui);
        self.particle_problems(ui, &item);
    }

    /// The Particle Emitter tab (UIC-100..124 rows).
    pub(crate) fn physics_emitter_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.particle_emitter().cloned() else {
            return;
        };
        let scene = &self.editor.scene;
        let systems: Vec<(Option<u64>, String)> = std::iter::once((None, "First Particles".into()))
            .chain(
                scene
                    .particle_systems()
                    .map(|s| (Some(s.id), s.name.clone())),
            )
            .collect();
        let meshes: Vec<(Option<u64>, String)> = std::iter::once((None, "None".into()))
            .chain(
                scene
                    .items
                    .iter()
                    .filter(|i| i.is_mesh() && !i.is_particles() && i.replicator.is_none())
                    .map(|i| (Some(i.id), i.name.clone())),
            )
            .collect();
        let range = scene
            .dynamics_solvers()
            .next()
            .and_then(|s| s.dynamics_solver())
            .map(|s| solver_range(scene, s))
            .unwrap_or((0, 0));
        let mut next = old.clone();
        // UIC-112: each row but the links and the frame range is a
        // channel (physics_emitter_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        let sources = element_sources(scene);
        crate::form::rows::section(ui, "Emitter", false, |ui| {
            emitter_rows(ui, item.id, &mut next, (&systems, &meshes), &light);
            element_rows(ui, item.id, &mut next, &sources);
        });
        crate::form::rows::section(ui, "Emission", false, |ui| {
            emission_rows(ui, &mut next, range, &light);
        });
        crate::form::rows::section(ui, "New Particles", false, |ui| {
            birth_rows(ui, &mut next, &light);
        });
        let mut value = None;
        crate::form::rows::section(ui, "Values", false, |ui| {
            value = self.sim_value_rows(
                ui,
                item.id,
                &old.values,
                &operandi_core::physics_values::KNOWN,
                None,
            );
        });
        if let Some(edit) = (value.map(|(name, v)| EmitterEdit::Value(name, v)))
            .or_else(|| emitter_change(&old, &next))
        {
            self.run(Command::Physics(PhysicsCommand::Particles(
                ParticleCommand::EditEmitter {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        self.particle_problems(ui, &item);
    }

    /// The solver problems that name `item`, in the error colour.
    fn particle_problems(&self, ui: &mut Ui, item: &operandi_core::Item) {
        let name = format!("{}:", item.name);
        let solvers: Vec<u64> = self.editor.scene.dynamics_solvers().map(|s| s.id).collect();
        for solver in solvers {
            for problem in self.editor.physics_problems(solver) {
                if problem.starts_with(&name) {
                    ui.colored_label(theme::error(), problem);
                }
            }
        }
    }

    /// A Particle Emitter's viewport lines: its shape in the item's space
    /// and an arrow along Y a constant size on screen (rays out for event
    /// emitters, a line to its mesh for a Surface emitter).
    pub(crate) fn particle_emitter_marks(
        &self,
        item: &operandi_core::Item,
        r: Rect,
        grow: f64,
    ) -> Option<Vec<Mark>> {
        let e = item.particle_emitter()?;
        let scene = &self.editor.scene;
        let world = scene.world_matrix(item.id).ok()?;
        let at = world.transform_point3(DVec3::ZERO);
        let mpp = self.camera.metres_per_pixel(at, r)?;
        let half =
            mpp * operandi_core::camera_light_defaults::GROUP_LOCATOR_GLYPH_POINTS * 0.5 * grow;
        let (_, turn, _) = world.to_scale_rotation_translation();
        let glyph = glam::DMat4::from_rotation_translation(turn, at);
        let mut marks = emitter_glyph(glyph, e.shape, half);
        marks.extend(shape_marks(world, e));
        if matches!(e.shape, EmitterShape::Surface | EmitterShape::Crests)
            && let Some(mesh) = e.surface.and_then(|id| scene.world_matrix(id).ok())
        {
            marks.push(Mark::Dotted([at, mesh.transform_point3(DVec3::ZERO)]));
        }
        Some(marks)
    }

    /// The simulated particles as balls on top of the view, far ones first:
    /// only where the graphics card doesn't draw them with the scene's
    /// depth (particle_gpu.rs), as without one or in a tool's preview.
    pub(crate) fn draw_particles(&self, painter: &egui::Painter, r: Rect) {
        let projector = self.camera.projector(r);
        for shown in shown_points(&self.editor.scene) {
            let data = &shown.data;
            let mut balls: Vec<(Pos2, f64, f32, usize)> = Vec::new();
            for (i, p) in data.positions.iter().enumerate().step_by(shown.step) {
                if let Some((c, z)) = projector.project(*p)
                    && r.contains(c)
                {
                    let size = data.sizes.get(i).copied().unwrap_or(1.0);
                    let px = (shown.radius * size * projector.pixels_per_metre(z)) as f32;
                    let [lo, hi] = shown.screen;
                    balls.push((c, z, px.clamp(lo, hi), i));
                }
            }
            // Far ones first, so near balls cover them.
            balls.sort_by(|a, b| b.1.total_cmp(&a.1));
            let own = shown.color_by.as_ref().and_then(|c| c.colors(data));
            for (c, _, px, i) in balls {
                match own.as_ref().and_then(|o| o.get(i)) {
                    Some(&[r, g, b]) => {
                        Ball::new(egui::Color32::from_rgb(r, g, b)).draw(painter, c, px)
                    }
                    None => shown.ball.draw(painter, c, px),
                }
            }
        }
    }
}

/// One item's simulated points and how they draw.
struct ShownBalls {
    item: u64,
    data: std::sync::Arc<operandi_core::physics_particles::PointData>,
    /// Every how manyth point draws.
    step: usize,
    /// Metres, at size 1, times the item's Display Size.
    radius: f64,
    /// The smallest and largest radius on screen, points.
    screen: [f32; 2],
    ball: Ball,
    /// Colours each point by a value instead of `ball`'s colour.
    color_by: Option<operandi_core::physics_point_values::ColorByValue>,
}

/// The simulated points of every shown item, unless a Replicator already
/// shows copies on them.
fn shown_points(scene: &operandi_core::Scene) -> Vec<ShownBalls> {
    let mut out = Vec::new();
    for (id, shown) in scene.particle_points.iter() {
        let Some(item) = scene.item(id) else {
            continue;
        };
        if !scene.shows(item) || shown.data.is_empty() {
            continue;
        }
        let replicated = scene.items.iter().any(|i| {
            scene.shows(i)
                && i.replicator
                    .as_deref()
                    .is_some_and(|rep| rep.point_source == id)
        });
        if replicated {
            continue;
        }
        let color = if scene.selection.has_item(id) {
            theme::viewport::selection()
        } else {
            crate::item_extras_ui::draw_options_color(item).unwrap_or_else(theme::viewport::locator)
        };
        // A grain is about one cell across; a particle its radius at its
        // size; whitewater a fifth of its liquid's cell, times its own
        // size (the points' sizes).
        let radius = match (item.continuum(), item.particles()) {
            (Some(c), _) => c.resolution * 0.5,
            (_, Some(p)) => p.radius * p.display_size,
            _ => (scene.whitewater_liquid(item).and_then(|l| l.continuum()))
                .map_or(0.0, |c| c.resolution * WHITEWATER_BALL),
        };
        // Display Size grows the largest ball on screen with it, so big
        // particles up close still show the size asked for.
        let display = item.particles().map_or(1.0, |p| p.display_size) as f32;
        let screen = [MIN_BALL, (MAX_BALL * display).max(MIN_BALL)];
        out.push(ShownBalls {
            item: id,
            data: shown.data.clone(),
            step: shown.data.len().div_ceil(MAX_DOTS).max(1),
            radius,
            screen,
            ball: Ball::new(color),
            // A selected item shows the selection colour (UIC-01), not
            // its values.
            color_by: (!scene.selection.has_item(id))
                .then(|| {
                    (item.particles().map(|p| &p.color_by))
                        .or(item.continuum().map(|c| &c.color_by))
                        .or(item.whitewater().map(|w| &w.color_by))
                        .filter(|c| c.is_on())
                        .map(|c| (**c).clone())
                })
                .flatten(),
        });
    }
    out
}

/// The simulated points for the graphics card (particle_gpu.rs), which
/// draws them with the scene's depth.
pub(crate) fn point_draws(
    scene: &operandi_core::Scene,
) -> impl Iterator<Item = crate::item_kinds_gpu::KindDraw> {
    shown_points(scene)
        .into_iter()
        .map(|shown| crate::item_kinds_gpu::KindDraw {
            kind: crate::particle_gpu::KIND,
            item: shown.item,
            // The points are in world space already.
            world: glam::DMat4::IDENTITY,
            selected: false,
            payload: std::sync::Arc::new(crate::particle_gpu::Payload {
                data: shown.data,
                step: shown.step,
                radius: shown.radius,
                screen_radius: shown.screen,
                colors: [shown.ball.rim, shown.ball.body, shown.ball.light],
                color_by: shown.color_by,
            }),
        })
}

/// Smallest and largest on-screen ball radius, points: far grains stay
/// visible, near ones don't fill the view.
pub(crate) const MIN_BALL: f32 = 1.5;
/// A whitewater particle's ball radius at size 1, times its liquid's cell.
const WHITEWATER_BALL: f64 = 0.2;
const MAX_BALL: f32 = 24.0;
/// Below this radius a ball is one flat dot. It was 2.5 points, which
/// turned particles flat a short way from the camera; at 1.5 (the
/// smallest ball) they stay lit balls at any distance (Leo, 2026-12-10).
const SHADED_FROM: f32 = 1.5;

/// A particle drawn as a lit ball: a dark rim, the body shifted toward the
/// light (up and left, as the viewport's headlight reads) and a small
/// highlight. Three flat discs, cheap enough for 50,000 points.
pub(crate) struct Ball {
    pub(crate) rim: egui::Color32,
    pub(crate) body: egui::Color32,
    pub(crate) light: egui::Color32,
}

impl Ball {
    pub(crate) fn new(color: egui::Color32) -> Ball {
        Ball {
            rim: egui::Color32::from_rgb(
                (f32::from(color.r()) * 0.45) as u8,
                (f32::from(color.g()) * 0.45) as u8,
                (f32::from(color.b()) * 0.45) as u8,
            ),
            body: color,
            light: egui::Color32::from_rgb(
                lerp_channel(color.r(), 0.6),
                lerp_channel(color.g(), 0.6),
                lerp_channel(color.b(), 0.6),
            ),
        }
    }

    /// Whether a ball `r` points across is drawn lit, not flat.
    pub(crate) fn shaded(r: f32) -> bool {
        r >= SHADED_FROM
    }

    fn draw(&self, painter: &egui::Painter, c: Pos2, r: f32) {
        if !Self::shaded(r) {
            painter.circle_filled(c, r, self.body);
            return;
        }
        painter.circle_filled(c, r, self.rim);
        painter.circle_filled(c + egui::vec2(-0.12, -0.12) * r, r * 0.82, self.body);
        painter.circle_filled(c + egui::vec2(-0.34, -0.34) * r, r * 0.28, self.light);
    }
}

/// `v` moved `t` of the way toward white.
fn lerp_channel(v: u8, t: f32) -> u8 {
    (f32::from(v) + (255.0 - f32::from(v)) * t).round() as u8
}

/// The glyph of one emitter in `frame`'s space, `half` metres across: an
/// arrow along Y, or rays for an event emitter.
fn emitter_glyph(frame: glam::DMat4, shape: EmitterShape, half: f64) -> Vec<Mark> {
    let p = |v: DVec3| frame.transform_point3(v * half);
    let mut marks = Vec::new();
    if shape.is_event() {
        for dir in [
            DVec3::X,
            -DVec3::X,
            DVec3::Y,
            -DVec3::Y,
            DVec3::Z,
            -DVec3::Z,
        ] {
            marks.push(Mark::Line([p(dir * 0.3), p(dir)]));
        }
        return marks;
    }
    marks.push(Mark::Line([p(DVec3::ZERO), p(DVec3::Y)]));
    let back = DVec3::Y * 0.65;
    marks.push(Mark::Fill(vec![
        p(DVec3::Y),
        p(back + DVec3::X * 0.15),
        p(back - DVec3::X * 0.15),
    ]));
    marks.push(Mark::Dot(p(DVec3::ZERO)));
    marks
}

/// The emitter's shape, dotted, in the item's own (scaled) space.
fn shape_marks(world: glam::DMat4, e: &ParticleEmitter) -> Vec<Mark> {
    let [x, y, z] = e.extent;
    let flat = world * glam::DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let n = RING_SEGMENTS;
    match e.shape {
        EmitterShape::Sphere => {
            let mut marks = ring(world, x, x, 0.0, n, true);
            marks.extend(ring(flat, x, x, 0.0, n, true));
            let side = world * glam::DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2);
            marks.extend(ring(side, x, x, 0.0, n, true));
            marks
        }
        EmitterShape::Disc => ring(flat, x, x, 0.0, n, true),
        EmitterShape::Box | EmitterShape::Crests => {
            let c = |i: usize| {
                world.transform_point3(DVec3::new(
                    if i & 1 == 0 { -x } else { x },
                    if i & 2 == 0 { -y } else { y },
                    if i & 4 == 0 { -z } else { z },
                ))
            };
            let mut marks = Vec::with_capacity(12);
            for i in 0..8 {
                for bit in [1, 2, 4] {
                    if i & bit == 0 {
                        marks.push(Mark::Dotted([c(i), c(i | bit)]));
                    }
                }
            }
            marks
        }
        _ => Vec::new(),
    }
}

/// A plain number row.
fn number(ui: &mut Ui, label: &str, value: &mut f64, speed: f64, range: (f64, f64), unit: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(3)
                .suffix(unit),
        );
    });
}

/// A whole-number row.
fn whole(ui: &mut Ui, label: &str, value: &mut u32, speed: f64, range: (u32, u32)) {
    let mut v = f64::from(*value);
    number(
        ui,
        label,
        &mut v,
        speed,
        (f64::from(range.0), f64::from(range.1)),
        "",
    );
    *value = v.round() as u32;
}

/// Enable, Solver, Radius, Mass, Drag, Gravity Scale, Max Particles,
/// Prototypes, Seed.
fn system_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ParticleSystem,
    solvers: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = ParticleSystem::default();
    light(&["particlesEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the particles in the scene without simulating them");
    let choices: Vec<(Option<u64>, &str)> = solvers.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("particles-solver-{id}"),
        "Solver",
        &mut next.solver,
        &choices,
    )
    .response
    .on_hover_text("The Dynamics Solver that simulates these particles");
    light(&["particlesRadius"], next.radius != new.radius);
    crate::option_row::field_row(ui, "Radius", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.radius)
                .speed(0.001)
                .range(1.0e-5..=operandi_core::physics_particles::SIZE_LIMIT)
                .distance(),
        )
        .on_hover_text("How big a particle of size 1 is when it collides");
    });
    light(&["particlesMass"], next.mass != new.mass);
    number(ui, "Mass", &mut next.mass, 0.01, (1.0e-9, 1.0e9), " kg");
    light(&["particlesDrag"], next.drag != new.drag);
    number(ui, "Drag", &mut next.drag, 0.01, (0.0, 1.0e4), " 1/s");
    light(
        &["particlesDragBySize"],
        next.drag_by_size != new.drag_by_size,
    );
    crate::option_row::check(ui, "Drag by Size", &mut next.drag_by_size)
        .on_hover_text("Drag is the rate at size 1: smaller particles slow more, bigger ones less");
    light(
        &["particlesGravityScale"],
        next.gravity_scale != new.gravity_scale,
    );
    number(
        ui,
        "Gravity Scale",
        &mut next.gravity_scale,
        0.01,
        (-1.0e3, 1.0e3),
        "",
    );
    light(
        &["particlesMaxCount"],
        next.max_particles != new.max_particles,
    );
    whole(
        ui,
        "Max Particles",
        &mut next.max_particles,
        100.0,
        (1, MAX_ALIVE),
    );
    light(&["particlesPrototypes"], next.prototypes != new.prototypes);
    whole(
        ui,
        "Prototypes",
        &mut next.prototypes,
        0.05,
        (1, MAX_PROTOTYPES),
    );
    light(&["particlesSeed"], next.seed != new.seed);
    whole(ui, "Seed", &mut next.seed, 1.0, (0, u32::MAX));
}

/// Collide, Bounce, Friction, Roll, Die on Hit, Push Bodies, Keep Apart.
fn collision_rows(ui: &mut Ui, next: &mut ParticleSystem, light: RowLights) {
    let new = ParticleSystem::default();
    light(&["particlesCollide"], next.collide != new.collide);
    crate::option_row::check(ui, "Collide", &mut next.collide)
        .on_hover_text("Bounce off bodies; off, particles pass through them");
    ui.gated_ui((!next.collide).then_some(COLLIDE_OFF), |ui| {
        light(&["particlesBounce"], next.bounce != new.bounce);
        number(ui, "Bounce", &mut next.bounce, 0.01, (0.0, 1.0), "");
        light(&["particlesFriction"], next.friction != new.friction);
        number(ui, "Friction", &mut next.friction, 0.01, (0.0, 1.0e3), "");
        light(&["particlesRoll"], next.roll != new.roll);
        crate::option_row::check(ui, "Roll", &mut next.roll)
            .on_hover_text("Friction turns particles so they roll instead of only sliding");
        light(&["particlesDieOnHit"], next.die_on_hit != new.die_on_hit);
        crate::option_row::check(ui, "Die on Hit", &mut next.die_on_hit)
            .on_hover_text("A particle dies the moment it hits a body");
        light(
            &["particlesPushBodies"],
            next.push_bodies != new.push_bodies,
        );
        crate::option_row::check(ui, "Push Bodies", &mut next.push_bodies).on_hover_text(
            "Particles push the Dynamic bodies they hit: a hail of balls knocks a light box \
             over, a stream of grit shoves a crate along",
        );
    });
    light(&["particlesKeepApart"], next.keep_apart != new.keep_apart);
    crate::option_row::check(ui, "Keep Apart", &mut next.keep_apart)
        .on_hover_text("Particles push each other apart to their size instead of passing through");
}

/// Display Size: how big the viewport draws the particles, only.
fn display_rows(ui: &mut Ui, next: &mut ParticleSystem) {
    let (lo, hi) = operandi_core::physics_particles::DISPLAY_SIZE_RANGE;
    crate::option_row::field_row(ui, "Display Size", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.display_size)
                .speed(0.01)
                .range(lo..=hi)
                .suffix("x"),
        )
        .on_hover_text(
            "How big the viewport draws the particles, times their own size. \
             Only the drawing: the simulation and its cache stay as they are",
        );
    });
}

/// Enable, Particles, Type, Size, Surface, Event System, Min Impulse.
fn emitter_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ParticleEmitter,
    (systems, meshes): (&[ItemChoice], &[ItemChoice]),
    light: RowLights,
) {
    let new = ParticleEmitter::default();
    light(&["emitterEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the emitter in the scene without emitting");
    let choices: Vec<(Option<u64>, &str)> = systems.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("emitter-system-{id}"),
        "Particles",
        &mut next.system,
        &choices,
    )
    .response
    .on_hover_text("The Particles item it feeds");
    let shapes: Vec<(EmitterShape, &str)> = EmitterShape::ALL
        .into_iter()
        .map(|s| (s, s.label()))
        .collect();
    light(&["emitterShape"], next.shape != new.shape);
    crate::option_row::choice(
        ui,
        &format!("emitter-type-{id}"),
        "Type",
        &mut next.shape,
        &shapes,
    )
    .response
    .on_hover_text(
        "Point, Sphere, Box and Disc emit from the emitter; Surface from a mesh; \
         Body Impacts, Particle Hits and Deaths, and Bond Breaks where those happen; \
         Element Values where particles, cloth points or bodies have a value; \
         Water Crests where an Ocean's sea foams",
    );
    let sized = matches!(
        next.shape,
        EmitterShape::Sphere | EmitterShape::Box | EmitterShape::Disc | EmitterShape::Crests
    );
    ui.gated_ui((!sized).then_some(SIZE_OFF), |ui| {
        let mut size = next.extent;
        light(
            &["emitterSizeX", "emitterSizeY", "emitterSizeZ"],
            next.extent != new.extent,
        );
        crate::option_row::vector(
            ui,
            "Size",
            &["X", "Y", "Z"],
            "Radius in X; box half sizes in X, Y and Z; Water Crests: the sea's half sizes \
             in X and Z (scaled with the item)",
            |ui, k| {
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut size[k])
                        .speed(0.01)
                        .range(0.0..=operandi_core::physics_particles::SIZE_LIMIT)
                        .distance(),
                );
            },
        );
        next.extent = size;
    });
    let from_mesh = matches!(next.shape, EmitterShape::Surface | EmitterShape::Crests);
    ui.gated_ui((!from_mesh).then_some(SURFACE_ONLY), |ui| {
        let choices: Vec<(Option<u64>, &str)> =
            meshes.iter().map(|(i, n)| (*i, n.as_str())).collect();
        crate::option_row::choice(
            ui,
            &format!("emitter-surface-{id}"),
            "Surface",
            &mut next.surface,
            &choices,
        )
        .response
        .on_hover_text(
            "The mesh whose polygons emit, along their normals; Water Crests: \
                 the mesh with an Ocean op whose sea emits",
        );
    });
    let follows = matches!(next.shape, EmitterShape::Hits | EmitterShape::Deaths);
    ui.gated_ui((!follows).then_some(EVENTS_ONLY), |ui| {
        let choices: Vec<(Option<u64>, &str)> = std::iter::once((None, "Its Own"))
            .chain(
                systems
                    .iter()
                    .filter(|(i, _)| i.is_some())
                    .map(|(i, n)| (*i, n.as_str())),
            )
            .collect();
        crate::option_row::choice(
            ui,
            &format!("emitter-events-{id}"),
            "Event System",
            &mut next.events_from,
            &choices,
        )
        .response
        .on_hover_text("The Particles whose hits or deaths emit");
    });
    ui.gated_ui(
        (next.shape != EmitterShape::Impacts).then_some(IMPACTS_ONLY),
        |ui| {
            light(&["emitterMinImpulse"], next.min_impulse != new.min_impulse);
            number(
                ui,
                "Min Impulse",
                &mut next.min_impulse,
                0.1,
                (0.0, 1.0e9),
                " N·s",
            );
        },
    );
    crest_rows(ui, next, light);
}

/// Crest Foam, for a Water Crests emitter.
fn crest_rows(ui: &mut Ui, next: &mut ParticleEmitter, light: RowLights) {
    ui.gated_ui(
        (next.shape != EmitterShape::Crests).then_some(CRESTS_ONLY),
        |ui| {
            light(
                &["emitterCrestFoam"],
                next.crest_foam != operandi_core::physics_particles::CREST_FOAM,
            );
            number(
                ui,
                "Crest Foam",
                &mut next.crest_foam,
                0.01,
                (0.0, operandi_core::physics_particles::MAX_CREST_FOAM),
                "",
            );
        },
    );
}

/// What an Element Values emitter can emit from: Particles items, cloths,
/// Material Bodies, Whitewaters, rigid bodies and Dynamics Solvers (all
/// their bodies).
fn element_sources(scene: &operandi_core::Scene) -> Vec<ItemChoice> {
    let fits = |i: &&operandi_core::Item| {
        i.is_particles()
            || i.cloth().is_some()
            || i.continuum().is_some()
            || i.whitewater().is_some()
            || i.physics_body().is_some()
    };
    let solvers = scene
        .dynamics_solvers()
        .map(|s| (Some(s.id), format!("All Bodies of {}", s.name)));
    std::iter::once((None, "Its Own".into()))
        .chain(
            (scene.items.iter())
                .filter(fits)
                .map(|i| (Some(i.id), i.name.clone())),
        )
        .chain(solvers)
        .collect()
}

/// Element Values: Elements From, Emit by Value, Inherit Values.
fn element_rows(ui: &mut Ui, id: u64, next: &mut ParticleEmitter, sources: &[ItemChoice]) {
    let off = (next.shape != EmitterShape::Elements).then_some(ELEMENTS_ONLY);
    ui.gated_ui(off, |ui| {
        let choices: Vec<(Option<u64>, &str)> =
            sources.iter().map(|(i, n)| (*i, n.as_str())).collect();
        crate::option_row::choice(
            ui,
            &format!("emitter-elements-{id}"),
            "Elements From",
            &mut next.events_from,
            &choices,
        )
        .response
        .on_hover_text(
            "The particles, cloth points, material points, whitewater or bodies new particles are born at",
        );
        by_value_row(ui, id, next);
        crate::option_row::check(ui, "Inherit Values", &mut next.inherit_values).on_hover_text(
            "New particles take their element's values (not the one that made them emit)",
        );
    });
}

/// Emit by Value: a simulation value's name, committed with Enter.
fn by_value_row(ui: &mut Ui, id: u64, next: &mut ParticleEmitter) {
    let key = egui::Id::new(("emitter-by-value", id));
    let shown = next.by_value.clone().unwrap_or_default();
    let mut text: String = ui.data_mut(|d| d.get_temp(key).unwrap_or(shown));
    crate::option_row::row(ui, "Emit by Value", |ui| {
        let r = ui.add(
            crate::controls::field_edit::singleline(&mut text)
                .desired_width(VALUE_NAME_WIDTH)
                .hint_text("a value"),
        );
        crate::numeric_tab::register(ui, &r, Some(&text));
        if r.changed() {
            ui.data_mut(|d| d.insert_temp(key, text.clone()));
        }
        if r.lost_focus() {
            ui.data_mut(|d| d.remove::<String>(key));
            if crate::numeric_tab::accepted(&r) {
                let name = text.trim();
                next.by_value = (!name.is_empty()).then(|| name.to_owned());
            }
        }
    })
    .response
    .on_hover_text(
        "A simulation value a rule sets: each element emits Rate particles per unit of it, \
         for example burst set to 1 for one frame",
    );
}

/// Rate, Burst, Start/End Frame (Auto follows the solver), Lifetime.
fn emission_rows(
    ui: &mut Ui,
    next: &mut ParticleEmitter,
    (start, end): (i64, i64),
    light: RowLights,
) {
    let new = ParticleEmitter::default();
    let unit = match next.shape {
        EmitterShape::Elements => " per element",
        shape if shape.is_event() => " per event",
        _ => " /s",
    };
    light(&["emitterRate"], next.rate != new.rate);
    number(
        ui,
        "Rate",
        &mut next.rate,
        1.0,
        (0.0, operandi_core::physics_particles::RATE_LIMIT),
        unit,
    );
    light(&["emitterBurst"], next.burst != new.burst);
    whole(ui, "Burst", &mut next.burst, 1.0, (0, MAX_ALIVE));
    for (label, value, shown) in [
        ("Start Frame", &mut next.start, start),
        ("End Frame", &mut next.end, end),
    ] {
        let mut auto = value.is_none();
        crate::option_row::check(ui, &format!("{label}: Solver Range"), &mut auto)
            .on_hover_text("Follow the solver's frame range");
        let mut frame = value.unwrap_or(shown);
        ui.gated_ui(auto.then_some("Follows the solver's frame range"), |ui| {
            crate::option_row::field_row(ui, label, |ui| {
                ui.add(crate::numeric_tab::DragValue::new(&mut frame).speed(0.2));
            });
        });
        *value = (!auto).then_some(frame);
    }
    light(&["emitterLifetime"], next.lifetime != new.lifetime);
    number(ui, "Lifetime", &mut next.lifetime, 0.05, (0.0, 1.0e6), " s");
    light(
        &["emitterLifetimeRandom"],
        next.lifetime_random != new.lifetime_random,
    );
    number(
        ui,
        "Lifetime Random",
        &mut next.lifetime_random,
        0.01,
        (0.0, 1.0),
        "",
    );
}

/// Speed, Speed Random, Spread, Inherit, Size, Size Random, Spin, Random
/// Rotation.
fn birth_rows(ui: &mut Ui, next: &mut ParticleEmitter, light: RowLights) {
    use operandi_core::physics_particles::SPEED_LIMIT;
    let new = ParticleEmitter::default();
    light(&["emitterSpeed"], next.speed != new.speed);
    number(
        ui,
        "Speed",
        &mut next.speed,
        0.05,
        (-SPEED_LIMIT, SPEED_LIMIT),
        " m/s",
    );
    light(
        &["emitterSpeedRandom"],
        next.speed_random != new.speed_random,
    );
    number(
        ui,
        "Speed Random",
        &mut next.speed_random,
        0.01,
        (0.0, 1.0),
        "",
    );
    light(&["emitterSpread"], next.spread != new.spread);
    number(ui, "Spread", &mut next.spread, 0.5, (0.0, 180.0), "°");
    light(&["emitterInherit"], next.inherit != new.inherit);
    number(
        ui,
        "Inherit Motion",
        &mut next.inherit,
        0.01,
        (0.0, 1.0),
        "",
    );
    light(&["emitterParticleSize"], next.size != new.size);
    number(ui, "Size", &mut next.size, 0.01, (1.0e-4, 1.0e4), "");
    light(&["emitterSizeRandom"], next.size_random != new.size_random);
    number(
        ui,
        "Size Random",
        &mut next.size_random,
        0.01,
        (0.0, 1.0),
        "",
    );
    light(&["emitterSpin"], next.spin != new.spin);
    number(ui, "Spin", &mut next.spin, 0.1, (0.0, 1.0e4), " rad/s");
    light(
        &["emitterRandomRotation"],
        next.random_rotation != new.random_rotation,
    );
    crate::option_row::check(ui, "Random Rotation", &mut next.random_rotation)
        .on_hover_text("Start every particle turned at random, else as the emitter");
}

/// The one setting the Particles tab changed this frame, as an edit.
fn system_change(old: &ParticleSystem, new: &ParticleSystem) -> Option<SystemEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(SystemEdit::Enabled(new.enabled)),
        (old.solver != new.solver).then_some(SystemEdit::Solver(new.solver)),
        (old.radius != new.radius).then_some(SystemEdit::Radius(new.radius)),
        (old.mass != new.mass).then_some(SystemEdit::Mass(new.mass)),
        (old.drag != new.drag).then_some(SystemEdit::Drag(new.drag)),
        (old.drag_by_size != new.drag_by_size).then_some(SystemEdit::DragBySize(new.drag_by_size)),
        (old.gravity_scale != new.gravity_scale)
            .then_some(SystemEdit::GravityScale(new.gravity_scale)),
        (old.collide != new.collide).then_some(SystemEdit::Collide(new.collide)),
        (old.bounce != new.bounce).then_some(SystemEdit::Bounce(new.bounce)),
        (old.friction != new.friction).then_some(SystemEdit::Friction(new.friction)),
        (old.roll != new.roll).then_some(SystemEdit::Roll(new.roll)),
        (old.die_on_hit != new.die_on_hit).then_some(SystemEdit::DieOnHit(new.die_on_hit)),
        (old.keep_apart != new.keep_apart).then_some(SystemEdit::KeepApart(new.keep_apart)),
        (old.push_bodies != new.push_bodies).then_some(SystemEdit::PushBodies(new.push_bodies)),
        (old.display_size != new.display_size).then_some(SystemEdit::DisplaySize(new.display_size)),
        super::physics_color_by_ui::change(&old.color_by, &new.color_by).map(SystemEdit::Color),
        (old.max_particles != new.max_particles)
            .then_some(SystemEdit::MaxParticles(new.max_particles)),
        (old.prototypes != new.prototypes).then_some(SystemEdit::Prototypes(new.prototypes)),
        (old.seed != new.seed).then_some(SystemEdit::Seed(new.seed)),
    ];
    edits.into_iter().flatten().next()
}

/// The one setting the Particle Emitter tab changed this frame, as an edit.
fn emitter_change(old: &ParticleEmitter, new: &ParticleEmitter) -> Option<EmitterEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(EmitterEdit::Enabled(new.enabled)),
        (old.system != new.system).then_some(EmitterEdit::System(new.system)),
        (old.shape != new.shape).then_some(EmitterEdit::Shape(new.shape)),
        (old.extent != new.extent).then_some(EmitterEdit::Extent(new.extent)),
        (old.surface != new.surface).then_some(EmitterEdit::Surface(new.surface)),
        (old.events_from != new.events_from).then_some(EmitterEdit::EventsFrom(new.events_from)),
        (old.by_value != new.by_value).then_some(EmitterEdit::ByValue(new.by_value.clone())),
        (old.inherit_values != new.inherit_values)
            .then_some(EmitterEdit::InheritValues(new.inherit_values)),
        (old.min_impulse != new.min_impulse).then_some(EmitterEdit::MinImpulse(new.min_impulse)),
        (old.crest_foam != new.crest_foam).then_some(EmitterEdit::CrestFoam(new.crest_foam)),
        (old.rate != new.rate).then_some(EmitterEdit::Rate(new.rate)),
        (old.burst != new.burst).then_some(EmitterEdit::Burst(new.burst)),
        (old.start != new.start).then_some(EmitterEdit::Start(new.start)),
        (old.end != new.end).then_some(EmitterEdit::End(new.end)),
        (old.lifetime != new.lifetime).then_some(EmitterEdit::Lifetime(new.lifetime)),
        (old.lifetime_random != new.lifetime_random)
            .then_some(EmitterEdit::LifetimeRandom(new.lifetime_random)),
        (old.speed != new.speed).then_some(EmitterEdit::Speed(new.speed)),
        (old.speed_random != new.speed_random)
            .then_some(EmitterEdit::SpeedRandom(new.speed_random)),
        (old.spread != new.spread).then_some(EmitterEdit::Spread(new.spread)),
        (old.inherit != new.inherit).then_some(EmitterEdit::Inherit(new.inherit)),
        (old.size != new.size).then_some(EmitterEdit::Size(new.size)),
        (old.size_random != new.size_random).then_some(EmitterEdit::SizeRandom(new.size_random)),
        (old.spin != new.spin).then_some(EmitterEdit::Spin(new.spin)),
        (old.random_rotation != new.random_rotation)
            .then_some(EmitterEdit::RandomRotation(new.random_rotation)),
    ];
    edits.into_iter().flatten().next()
}
