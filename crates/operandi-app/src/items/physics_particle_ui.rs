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
        crate::form::rows::section(ui, "Particles", false, |ui| {
            system_rows(ui, item.id, &mut next, &solvers);
        });
        crate::form::rows::section(ui, "Collisions", false, |ui| {
            collision_rows(ui, &mut next);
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
        crate::form::rows::section(ui, "Emitter", false, |ui| {
            emitter_rows(ui, item.id, &mut next, (&systems, &meshes), &light);
        });
        crate::form::rows::section(ui, "Emission", false, |ui| {
            emission_rows(ui, &mut next, range, &light);
        });
        crate::form::rows::section(ui, "New Particles", false, |ui| {
            birth_rows(ui, &mut next, &light);
        });
        if let Some(edit) = emitter_change(&old, &next) {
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
        if e.shape == EmitterShape::Surface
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
            let mut balls: Vec<(Pos2, f64, f32)> = Vec::new();
            for (i, p) in data.positions.iter().enumerate().step_by(shown.step) {
                if let Some((c, z)) = projector.project(*p)
                    && r.contains(c)
                {
                    let size = data.sizes.get(i).copied().unwrap_or(1.0);
                    let px = (shown.radius * size * projector.pixels_per_metre(z)) as f32;
                    balls.push((c, z, px.clamp(MIN_BALL, MAX_BALL)));
                }
            }
            // Far ones first, so near balls cover them.
            balls.sort_by(|a, b| b.1.total_cmp(&a.1));
            for (c, _, px) in balls {
                shown.ball.draw(painter, c, px);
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
    /// Metres, at size 1.
    radius: f64,
    ball: Ball,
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
        // size.
        let radius = match (item.continuum(), item.particles()) {
            (Some(c), _) => c.resolution * 0.5,
            (_, Some(p)) => p.radius,
            _ => 0.0,
        };
        out.push(ShownBalls {
            item: id,
            data: shown.data.clone(),
            step: shown.data.len().div_ceil(MAX_DOTS).max(1),
            radius,
            ball: Ball::new(color),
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
                screen_radius: [MIN_BALL, MAX_BALL],
                colors: [shown.ball.rim, shown.ball.body, shown.ball.light],
            }),
        })
}

/// Smallest and largest on-screen ball radius, points: far grains stay
/// visible, near ones don't fill the view.
pub(crate) const MIN_BALL: f32 = 1.5;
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
        EmitterShape::Box => {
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
fn system_rows(ui: &mut Ui, id: u64, next: &mut ParticleSystem, solvers: &[(Option<u64>, String)]) {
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
    crate::option_row::field_row(ui, "Radius", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.radius)
                .speed(0.001)
                .range(1.0e-5..=operandi_core::physics_particles::SIZE_LIMIT)
                .distance(),
        )
        .on_hover_text("How big a particle of size 1 is when it collides");
    });
    number(ui, "Mass", &mut next.mass, 0.01, (1.0e-9, 1.0e9), " kg");
    number(ui, "Drag", &mut next.drag, 0.01, (0.0, 1.0e4), " 1/s");
    number(
        ui,
        "Gravity Scale",
        &mut next.gravity_scale,
        0.01,
        (-1.0e3, 1.0e3),
        "",
    );
    whole(
        ui,
        "Max Particles",
        &mut next.max_particles,
        100.0,
        (1, MAX_ALIVE),
    );
    whole(
        ui,
        "Prototypes",
        &mut next.prototypes,
        0.05,
        (1, MAX_PROTOTYPES),
    );
    whole(ui, "Seed", &mut next.seed, 1.0, (0, u32::MAX));
}

/// Collide, Bounce, Friction, Roll, Die on Hit.
fn collision_rows(ui: &mut Ui, next: &mut ParticleSystem) {
    crate::option_row::check(ui, "Collide", &mut next.collide)
        .on_hover_text("Bounce off bodies; off, particles pass through them");
    ui.gated_ui((!next.collide).then_some(COLLIDE_OFF), |ui| {
        number(ui, "Bounce", &mut next.bounce, 0.01, (0.0, 1.0), "");
        number(ui, "Friction", &mut next.friction, 0.01, (0.0, 1.0e3), "");
        crate::option_row::check(ui, "Roll", &mut next.roll)
            .on_hover_text("Friction turns particles so they roll instead of only sliding");
        crate::option_row::check(ui, "Die on Hit", &mut next.die_on_hit)
            .on_hover_text("A particle dies the moment it hits a body");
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
         Body Impacts, Particle Hits and Deaths, and Bond Breaks where those happen",
    );
    let sized = matches!(
        next.shape,
        EmitterShape::Sphere | EmitterShape::Box | EmitterShape::Disc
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
            "Radius in X; box half sizes in X, Y and Z (scaled with the item)",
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
    ui.gated_ui(
        (next.shape != EmitterShape::Surface).then_some(SURFACE_ONLY),
        |ui| {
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
            .on_hover_text("The mesh whose polygons emit, along their normals");
        },
    );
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
}

/// Rate, Burst, Start/End Frame (Auto follows the solver), Lifetime.
fn emission_rows(
    ui: &mut Ui,
    next: &mut ParticleEmitter,
    (start, end): (i64, i64),
    light: RowLights,
) {
    let new = ParticleEmitter::default();
    let unit = if next.shape.is_event() {
        " per event"
    } else {
        " /s"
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
        (old.gravity_scale != new.gravity_scale)
            .then_some(SystemEdit::GravityScale(new.gravity_scale)),
        (old.collide != new.collide).then_some(SystemEdit::Collide(new.collide)),
        (old.bounce != new.bounce).then_some(SystemEdit::Bounce(new.bounce)),
        (old.friction != new.friction).then_some(SystemEdit::Friction(new.friction)),
        (old.roll != new.roll).then_some(SystemEdit::Roll(new.roll)),
        (old.die_on_hit != new.die_on_hit).then_some(SystemEdit::DieOnHit(new.die_on_hit)),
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
        (old.min_impulse != new.min_impulse).then_some(EmitterEdit::MinImpulse(new.min_impulse)),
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
