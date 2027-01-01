//! Sand, snow, soil and liquids in the app (physics stages 8 and 10, app
//! side): the Material tab of a material body. The simulated grains show
//! through the evaluated scene as points, like a Particles item's; a
//! selected material body also shows its domain as a box.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Continuum)`,
//! the same operations `operandi.physics.continuum.*` run (UIC-225).
//! Labels and defaults are provisional (PHYS-Q20).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_continua::{
    CONTINUUM_PRESETS, ContinuumEdit, ContinuumKind, ContinuumMethod, ContinuumPreset,
    ContinuumSettings, MAX_ITERATIONS, MAX_LIQUID_DENSITY, MAX_LIQUID_VISCOSITY, MAX_NARROW_BAND,
    MAX_POISSON_RATIO, MAX_SEPARATION, MAX_SURFACE_TENSION, MIN_LIQUID_DENSITY, RESOLUTION_RANGE,
};
use operandi_core::physics_continua_commands::ContinuumCommand;
use operandi_core::physics_estimate::{self, Estimate};
use operandi_core::physics_smoke::{MAX_CFL, MAX_SUBSTEPS, MIN_CFL};
use operandi_core::physics_values::SLEEP;

/// The Properties tab of a sand, snow, soil or liquid mesh.
pub(crate) const MATERIAL_TAB: &str = "Material Body";

const COLLIDE_OFF: &str = "Switch Collide on first";
const NOT_SAND: &str = "Only sand and soil pile at an angle";
const NOT_SOIL: &str = "Only soil holds together";
const NOT_SOLID: &str = "Liquids have no stiffness";
const NOT_SLURRY: &str = "Only slurry has these";
const NOT_LIQUID: &str = "Only Liquid (FLIP) has these";
const KEEPS_SWIRLS: &str = "Switch Keep Swirls off first";
const NOT_KEPT_FULL: &str = "Switch Keep Full on first";
const NOT_SNOW: &str = "Only snow has these";
const NOT_MPM: &str = "Liquid (FLIP) has no material values yet";
const FLIP_HAS_NO_METHOD: &str = "Liquid (FLIP) has its own solver";
const MLS_HAS_NO_ITERATIONS: &str = "Only Position Based relaxes in iterations";
const PB_HAS_NO_STIFFNESS: &str = "Position Based leaves stiffness aside";
/// The Preset row's text when the values match no preset.
const CUSTOM: &str = "Custom";

impl Operandi {
    /// The Material Body tab (UIC-100..124 rows).
    pub(crate) fn physics_continuum_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.continuum().cloned() else {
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
        let bounds = world_bounds(&self.editor.scene, &item);
        // The rows show the numbers the solver uses: where the body keeps
        // "the type's own", that value is filled in (an edit writes it).
        let old = old.resolved();
        let mut next = old.clone();
        // UIC-112: each row that is a channel shows its key light
        // (physics/*_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        let mut preset = None;
        crate::form::rows::section(ui, "Material", false, |ui| {
            material_rows(ui, item.id, &mut next, &solvers, &light);
            let estimate = paced(ui, (item.id, "estimate"), || {
                physics_estimate::material(&self.editor.scene, &item)
            });
            estimate_row(ui, estimate, "Resolution");
            method_rows(ui, item.id, &mut next, &light);
            preset = preset_row(ui, item.id, &old);
        });
        crate::form::rows::section(ui, "Material Values", false, |ui| {
            material_value_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Melting", false, |ui| {
            super::physics_continua_melting_ui::melting_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Domain", false, |ui| {
            domain_rows(ui, &mut next, bounds, &light);
        });
        crate::form::rows::section(ui, "Behaviour", false, |ui| {
            behaviour_rows(ui, &mut next, &light);
        });
        if old.kind.is_flip() {
            let sources = super::physics_liquid_take_ui::take_sources(&self.editor.scene, item.id);
            crate::form::rows::section(ui, "Take In", false, |ui| {
                super::physics_liquid_take_ui::take_rows(ui, item.id, &mut next, &sources);
            });
        }
        crate::form::rows::section(ui, "Display", false, |ui| {
            super::physics_color_by_ui::rows(
                ui,
                egui::Id::new(("material color by", item.id)),
                &mut next.color_by,
            );
        });
        let mut value = None;
        crate::form::rows::section(ui, "Values", false, |ui| {
            let known: &super::physics_values_ui::Known = if old.kind.is_flip() {
                &operandi_core::physics_values::LIQUID_KNOWN
            } else {
                &operandi_core::physics_values::KNOWN
            };
            value = self.sim_value_rows(ui, item.id, &old.values, known, None);
        });
        self.add_particle_surface_button(ui);
        self.add_whitewater_button(ui, old.kind.is_flip());
        if crate::option_row::button(ui, "Remove Material")
            .on_hover_text("Take the sand, snow, soil or liquid off this mesh")
            .clicked()
        {
            self.run(Command::Physics(PhysicsCommand::Continuum(
                ContinuumCommand::Remove {
                    items: self.editor.scene.picked_items(),
                },
            )));
            return;
        }
        if let Some(edit) = preset
            .map(ContinuumEdit::Preset)
            .or_else(|| value.map(|(name, v)| ContinuumEdit::Value(name, v)))
            .or_else(|| continuum_change(&old, &next))
        {
            self.run(Command::Physics(PhysicsCommand::Continuum(
                ContinuumCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        let name = format!("{}:", item.name);
        let solvers: Vec<u64> = self.editor.scene.dynamics_solvers().map(|s| s.id).collect();
        for solver in solvers {
            for problem in self.editor.physics_problems(solver) {
                if problem.starts_with(&name) {
                    ui.colored_label(ui.visuals().error_fg_color, problem);
                }
            }
        }
    }

    /// The box `item`'s material is simulated in, while it is selected, as a
    /// Smoke Domain shows its own (Leo, 2026-12-18). Without a simulation
    /// (the solver refused it, say a domain too big) the box its Domain
    /// rows ask for, dashed. One that grows follows the material.
    pub(crate) fn draw_material_domain(
        &self,
        painter: &egui::Painter,
        r: Rect,
        item: &operandi_core::Item,
    ) {
        let scene = &self.editor.scene;
        if !scene.selection.has_item(item.id)
            || !scene.drawn_in_viewport(item.id, self.display.settings.drawing.locators)
        {
            return;
        }
        let Some((corners, simulated)) = self.material_domain(item) else {
            return;
        };
        let stroke = Stroke::new(1.0f32, theme::viewport::selection());
        let world = glam::DMat4::IDENTITY;
        self.draw_box_edges(painter, r, corners, world, stroke, !simulated);
    }

    /// `item`'s domain in world space, and whether it is the simulated one.
    pub(crate) fn material_domain(&self, item: &operandi_core::Item) -> Option<([DVec3; 2], bool)> {
        let settings = item.continuum()?;
        if settings.grow
            && let Some(shown) = self.editor.scene.particle_points.get(item.id)
        {
            return shown.bounds().map(|corners| (corners, true));
        }
        if let Some(corners) = self.editor.physics_material_domains().get(&item.id) {
            return Some((*corners, true));
        }
        let (lo, hi) = world_bounds(&self.editor.scene, item);
        let (lo, hi) = settings.domain(lo, hi);
        (lo.is_finite() && hi.is_finite()).then_some(([lo, hi], false))
    }
}

/// The answer of `work`, worked out again every frame while that is quick.
/// It goes over whole meshes: when that takes long, the last answer stands
/// for [`REST`] times as long, so a heavy mesh doesn't slow the window.
pub(crate) fn paced<T: Clone + Send + Sync + 'static>(
    ui: &Ui,
    key: impl std::hash::Hash,
    work: impl FnOnce() -> T,
) -> T {
    /// Takes at most a thirtieth of the time.
    const REST: u32 = 30;
    /// Quicker than this is worked out every frame.
    const QUICK: std::time::Duration = std::time::Duration::from_micros(500);
    let id = egui::Id::new(("paced", key));
    let start = std::time::Instant::now();
    if let Some((answer, next)) = ui.data(|d| d.get_temp::<(T, std::time::Instant)>(id))
        && start < next
    {
        return answer;
    }
    let answer = work();
    let took = start.elapsed();
    if took > QUICK {
        let next = std::time::Instant::now() + took * REST;
        ui.data_mut(|d| d.insert_temp(id, (answer.clone(), next)));
    }
    answer
}

/// How much there will be to simulate, before it is: in the error colour
/// past what the solver takes, where a larger `setting` helps.
pub(crate) fn estimate_row(ui: &mut Ui, estimate: Option<Estimate>, setting: &str) {
    let Some(estimate) = estimate else {
        return;
    };
    if estimate.too_many() {
        let text = format!("That is {}. Use a larger {setting}", estimate.text());
        ui.colored_label(ui.visuals().error_fg_color, text);
        return;
    }
    crate::option_row::value(ui, "Estimate", &estimate.amount()).on_hover_text(format!(
        "About how much there is at the start. Half the {setting} is eight times as much",
    ));
    crate::option_row::value(ui, "Frame Size", &estimate.frame_size())
        .on_hover_text("About how much memory each simulated frame takes");
}

/// The mesh's world bounds, for the automatic domain shown in the rows.
fn world_bounds(scene: &operandi_core::Scene, item: &operandi_core::Item) -> (DVec3, DVec3) {
    let Ok(world) = scene.world_matrix(item.id) else {
        return (DVec3::ZERO, DVec3::ZERO);
    };
    item.mesh
        .vertices
        .iter()
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            let w = world.transform_point3(*p);
            (lo.min(w), hi.max(w))
        })
}

fn number(ui: &mut Ui, label: &str, value: &mut f64, speed: f64, range: (f64, f64), unit: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(4)
                .suffix(unit),
        );
    });
}

fn distance(ui: &mut Ui, label: &str, value: &mut f64, range: (f64, f64), tip: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(0.001)
                .range(range.0..=range.1)
                .distance(),
        )
        .on_hover_text(tip);
    });
}

/// Enable, Solver, Type, Resolution, Start Velocity, Gravity Scale.
fn material_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut ContinuumSettings,
    solvers: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = ContinuumSettings::default();
    light(&["continuumEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the mesh as it is without simulating it");
    let choices: Vec<(Option<u64>, &str)> = solvers.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("continuum-solver-{id}"),
        "Solver",
        &mut next.solver,
        &choices,
    )
    .response
    .on_hover_text("The Dynamics Solver that simulates this material");
    let kinds: Vec<(ContinuumKind, &str)> =
        ContinuumKind::ALL.iter().map(|k| (*k, k.label())).collect();
    light(&["continuumType"], next.kind != new.kind);
    crate::option_row::choice(
        ui,
        &format!("continuum-kind-{id}"),
        "Type",
        &mut next.kind,
        &kinds,
    )
    .response
    .on_hover_text(
        "Sand, Snow, Soil, Slurry and Jelly run on the material-point solver; Liquid on the FLIP solver",
    );
    light(&["continuumResolution"], next.resolution != new.resolution);
    distance(
        ui,
        "Resolution",
        &mut next.resolution,
        RESOLUTION_RANGE,
        "Distance between grains (Liquid: voxel size). Half the size is eight times the points and much slower",
    );
    light(
        &[
            "continuumVelocityX",
            "continuumVelocityY",
            "continuumVelocityZ",
        ],
        next.velocity != new.velocity,
    );
    crate::option_row::vector(
        ui,
        "Start Velocity",
        &["X", "Y", "Z"],
        "m/s the material starts with, world space",
        |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.velocity[k])
                    .speed(0.01)
                    .max_decimals(3)
                    .suffix(" m/s"),
            );
        },
    );
    light(
        &["continuumGravityScale"],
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
}

/// Method and Iterations: how the material-point solver solves the body
/// (greyed for Liquid, which runs on FLIP; Iterations greyed with MLS,
/// UIC-92).
fn method_rows(ui: &mut Ui, id: u64, next: &mut ContinuumSettings, light: RowLights) {
    let new = ContinuumSettings::default();
    ui.gated_ui(next.kind.is_flip().then_some(FLIP_HAS_NO_METHOD), |ui| {
        let methods: Vec<(ContinuumMethod, &str)> = ContinuumMethod::ALL
            .iter()
            .map(|m| (*m, m.label()))
            .collect();
        light(&["continuumMethod"], next.method != new.method);
        crate::option_row::choice(
            ui,
            &format!("continuum-method-{id}"),
            "Method",
            &mut next.method,
            &methods,
        )
        .response
        .on_hover_text(
            "MLS: stiffness-based, many short steps. Position Based: relaxes the \
             material's shape a few times a step, so steps can be far longer; \
             faster for sand and soil, a little softer",
        );
        let pb = next.method == ContinuumMethod::PositionBased;
        ui.gated_ui((!pb).then_some(MLS_HAS_NO_ITERATIONS), |ui| {
            light(&["continuumIterations"], next.iterations != new.iterations);
            crate::option_row::field_row(ui, "Iterations", |ui| {
                let mut n = f64::from(next.iterations);
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut n)
                        .speed(0.1)
                        .range(1.0..=f64::from(MAX_ITERATIONS))
                        .max_decimals(0),
                )
                .on_hover_text("Relaxations a step: more is stiffer and slower");
                next.iterations = n.round() as u32;
            });
        });
    });
}

/// Density, Stiffness, Poisson's Ratio, Friction Angle, Cohesion, snow's
/// Critical Compression, Critical Stretch and Hardening, Bulk Modulus and
/// Viscosity: the material law's numbers, each greyed where the type's law
/// doesn't read it (UIC-100..124 rows).
fn material_value_rows(ui: &mut Ui, next: &mut ContinuumSettings) {
    let kind = next.kind;
    let mpm = !kind.is_flip();
    let solid = kind.is_mpm_solid();
    ui.gated_ui((!mpm).then_some(NOT_MPM), |ui| {
        crate::option_row::field_row(ui, "Density", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.density)
                    .speed(1.0)
                    .range(0.0..=1.0e5)
                    .suffix(" kg/m³"),
            )
            .on_hover_text("Mass per cubic metre; heavier material hits harder");
        });
    });
    let pb = next.method == ContinuumMethod::PositionBased;
    let stiffness = if !solid {
        Some(NOT_SOLID)
    } else {
        pb.then_some(PB_HAS_NO_STIFFNESS)
    };
    ui.gated_ui(stiffness, |ui| {
        crate::option_row::field_row(ui, "Stiffness", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.stiffness)
                    .speed(1000.0)
                    .range(0.0..=1.0e10)
                    .suffix(" Pa"),
            )
            .on_hover_text(
                "Young's modulus: how hard it springs back. Stiffer is slower to simulate",
            );
        });
        optional_number(
            ui,
            "Poisson's Ratio",
            &mut next.poisson_ratio,
            (0.005, (0.0, MAX_POISSON_RATIO), ""),
            "How much it bulges sideways when squeezed: 0 not at all, near 0.5 keeps its volume",
        );
    });
    let piles = matches!(kind, ContinuumKind::Sand | ContinuumKind::Soil);
    ui.gated_ui((!piles).then_some(NOT_SAND), |ui| {
        number(
            ui,
            "Friction Angle",
            &mut next.friction_angle,
            0.5,
            (0.0, 89.0),
            "°",
        );
    });
    ui.gated_ui((kind != ContinuumKind::Soil).then_some(NOT_SOIL), |ui| {
        number(
            ui,
            "Cohesion",
            &mut next.cohesion,
            10.0,
            (0.0, 1.0e8),
            " Pa",
        );
    });
    ui.gated_ui((kind != ContinuumKind::Snow).then_some(NOT_SNOW), |ui| {
        snow_rows(ui, next);
    });
    let slurry = (kind != ContinuumKind::Slurry).then_some(NOT_SLURRY);
    ui.gated_ui(slurry, |ui| {
        optional_number(
            ui,
            "Bulk Modulus",
            &mut next.bulk_modulus,
            (1000.0, (1.0, 1.0e10), " Pa"),
            "How hard it resists being squeezed. Higher keeps its volume better and is slower to simulate",
        );
        number(
            ui,
            "Viscosity",
            &mut next.viscosity,
            0.01,
            (0.0, 1.0e5),
            " Pa·s",
        );
    });
}

/// Snow's Critical Compression, Critical Stretch and Hardening.
fn snow_rows(ui: &mut Ui, next: &mut ContinuumSettings) {
    optional_number(
        ui,
        "Critical Compression",
        &mut next.critical_compression,
        (0.001, (1.0e-4, 0.9), ""),
        "How far it can be squeezed (share of its size) before it packs for good",
    );
    optional_number(
        ui,
        "Critical Stretch",
        &mut next.critical_stretch,
        (0.0005, (0.0, 1.0), ""),
        "How far it can be pulled (share of its size) before it breaks apart",
    );
    optional_number(
        ui,
        "Hardening",
        &mut next.hardening,
        (0.1, (0.0, 100.0), ""),
        "How much harder snow gets where it was packed",
    );
}

/// A number row for a setting that may still be the type's own; the tab
/// shows resolved settings, so it always holds a number here.
fn optional_number(
    ui: &mut Ui,
    label: &str,
    value: &mut Option<f64>,
    (speed, range, unit): (f64, (f64, f64), &str),
    tip: &str,
) {
    let Some(v) = value.as_mut() else {
        return;
    };
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(v)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(4)
                .suffix(unit),
        )
        .on_hover_text(tip);
    });
}

/// Grow, or the box: Automatic with Margin, or its corners.
fn domain_rows(
    ui: &mut Ui,
    next: &mut ContinuumSettings,
    bounds: (DVec3, DVec3),
    light: RowLights,
) {
    let new = ContinuumSettings::default();
    light(&["continuumGrow"], next.grow != new.grow);
    crate::option_row::check(ui, "Grow", &mut next.grow).on_hover_text(
        "The material moves freely and the solver follows it; off holds it in a box with walls",
    );
    if next.grow {
        return;
    }
    let mut auto = next.domain_min.is_none();
    crate::option_row::check(ui, "Automatic", &mut auto)
        .on_hover_text("The box the material moves in: the mesh's bounds grown by Margin");
    if !auto && next.domain_min.is_none() {
        // Switched off: start from the box it had.
        let (lo, hi) = next.domain(bounds.0, bounds.1);
        next.domain_min = Some(lo);
        next.domain_max = Some(hi);
    } else if auto {
        next.domain_min = None;
        next.domain_max = None;
    }
    if auto {
        light(
            &["continuumDomainMargin"],
            next.domain_margin != new.domain_margin,
        );
        distance(
            ui,
            "Margin",
            &mut next.domain_margin,
            (0.0, 1.0e3),
            "How far the box reaches past the mesh on every side; its sides are walls",
        );
        return;
    }
    for (label, corner) in [("Min", &mut next.domain_min), ("Max", &mut next.domain_max)] {
        let Some(v) = corner.as_mut() else {
            continue;
        };
        crate::option_row::vector(ui, label, &["X", "Y", "Z"], "", |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut v[k])
                    .speed(0.01)
                    .distance(),
            );
        });
    }
}

/// Collision settings and the liquid-only controls.
fn behaviour_rows(ui: &mut Ui, next: &mut ContinuumSettings, light: RowLights) {
    let new = ContinuumSettings::default();
    let flip = next.kind.is_flip();
    let mpm = !flip;
    light(&["continuumCollide"], next.collide != new.collide);
    crate::option_row::check(ui, "Collide", &mut next.collide)
        .on_hover_text("Bodies push the material aside");
    ui.gated_ui((!next.collide).then_some(COLLIDE_OFF), |ui| {
        light(
            &["continuumPushBodies"],
            next.push_bodies != new.push_bodies,
        );
        crate::option_row::check(ui, "Push Bodies", &mut next.push_bodies).on_hover_text(if flip {
            "The liquid pushes the Dynamic bodies it touches: they float, sink or are \
             carried along"
        } else {
            "The material pushes the Dynamic bodies it touches: they land on it, \
             are carried along or buried"
        });
    });
    ui.gated_ui(
        (!next.collide || flip).then_some(if flip { NOT_LIQUID } else { COLLIDE_OFF }),
        |ui| {
            light(&["continuumFriction"], next.friction != new.friction);
            number(ui, "Friction", &mut next.friction, 0.01, (0.0, 10.0), "");
        },
    );
    ui.gated_ui(mpm.then_some(NOT_LIQUID), |ui| liquid_rows(ui, next, light));
}

/// The liquid's own Viscosity and Density.
fn thickness_rows(ui: &mut Ui, next: &mut ContinuumSettings, light: RowLights) {
    let new = ContinuumSettings::default();
    light(
        &["continuumLiquidViscosity"],
        next.liquid_viscosity != new.liquid_viscosity,
    );
    crate::option_row::field_row(ui, "Viscosity", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.liquid_viscosity)
                .speed(0.01)
                .range(0.0..=MAX_LIQUID_VISCOSITY)
                .max_decimals(4)
                .suffix(" Pa·s"),
        )
        .on_hover_text(
            "How thick the liquid is: thick liquid flows slowly, folds and coils. \
             Water is 0.001, maple syrup about 0.2, honey 2 to 10. 0 is none",
        );
    });
    light(
        &["continuumLiquidDensity"],
        next.liquid_density != new.liquid_density,
    );
    crate::option_row::field_row(ui, "Density", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.liquid_density)
                .speed(1.0)
                .range(MIN_LIQUID_DENSITY..=MAX_LIQUID_DENSITY)
                .suffix(" kg/m³"),
        )
        .on_hover_text(
            "How heavy the liquid is: the same Viscosity slows a heavier liquid less, \
             and bodies float higher in it. Water is 1000, syrup about 1330",
        );
    });
    interface_rows(ui, next, light);
}

/// Interface Tension and Separation: between parts of the liquid whose
/// particles carry different `density` values.
fn interface_rows(ui: &mut Ui, next: &mut ContinuumSettings, light: RowLights) {
    light(
        &["continuumInterfaceTension"],
        next.interface_tension != 0.0,
    );
    crate::option_row::field_row(ui, "Interface Tension", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.interface_tension)
                .speed(0.001)
                .range(0.0..=MAX_SURFACE_TENSION)
                .max_decimals(4)
                .suffix(" N/m"),
        )
        .on_hover_text(
            "Where parts of the liquid with different density values meet, pulls the \
             border between them smooth and round. Oil on water is about 0.03. 0 is none",
        );
    });
    light(&["continuumSeparation"], next.separation != 0.0);
    crate::option_row::field_row(ui, "Separation", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.separation)
                .speed(0.01)
                .range(0.0..=MAX_SEPARATION)
                .max_decimals(3)
                .suffix(" s"),
        )
        .on_hover_text(
            "How readily parts of different density unmix: the lighter drifts up through \
             the mix, the heavier down. 0.1 unmixes oil and water in a second or two. \
             0 keeps them mixed where they were stirred, like milk in coffee",
        );
    });
}

/// Start Asleep (Liquid): the `sleep` value on every particle, so the
/// liquid stands in its shape until a moving body touches it.
fn asleep_row(ui: &mut Ui, next: &mut ContinuumSettings) {
    let mut asleep = next.values.get(SLEEP).is_some_and(|v| *v > 0.5);
    let was = asleep;
    crate::option_row::check(ui, "Start Asleep", &mut asleep).on_hover_text(
        "The liquid holds still in its starting shape, even in the air, until a moving \
         body touches it; then all of it flows. Sets the sleep value",
    );
    if asleep != was {
        operandi_core::physics_values::set(&mut next.values, SLEEP, asleep.then_some(1.0));
    }
}

/// Keep Full and the frames it fills in (Liquid): the mesh as a tap.
fn source_rows(ui: &mut Ui, next: &mut ContinuumSettings, light: RowLights) {
    light(&["continuumKeepFull"], next.keep_full);
    crate::option_row::check(ui, "Keep Full", &mut next.keep_full).on_hover_text(
        "The mesh stays full of liquid, and what leaves it at Start Velocity pours on: \
         a tap or a nozzle. Off fills it once, at the start",
    );
    ui.gated_ui((!next.keep_full).then_some(NOT_KEPT_FULL), |ui| {
        crate::physics_smoke_ui::frame_row(ui, "Keep Full Start", &mut next.keep_full_start);
        crate::physics_smoke_ui::frame_row(ui, "Keep Full End", &mut next.keep_full_end);
    });
}

/// Keep Full, Start Asleep, Keep Swirls, Splashiness, Even Particles,
/// Surface Tension, Viscosity, Density, Narrow Band, Max Substeps, CFL
/// Number, Sticky Walls, Open Top (Liquid).
fn liquid_rows(ui: &mut Ui, next: &mut ContinuumSettings, light: RowLights) {
    let new = ContinuumSettings::default();
    source_rows(ui, next, light);
    asleep_row(ui, next);
    light(&["continuumKeepSwirls"], next.apic != new.apic);
    crate::option_row::check(ui, "Keep Swirls", &mut next.apic).on_hover_text(
        "Carries the liquid's turning between particles and grid (APIC): \
         swirls and splashes keep their shape. Off: the older FLIP blend \
         that Splashiness sets",
    );
    ui.gated_ui(next.apic.then_some(KEEPS_SWIRLS), |ui| {
        light(&["continuumSplashiness"], next.flip_ratio != new.flip_ratio);
        crate::option_row::field_row(ui, "Splashiness", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.flip_ratio)
                    .speed(0.01)
                    .range(0.0..=1.0)
                    .max_decimals(3),
            )
            .on_hover_text("1 lively and splashy, 0 calm and thick");
        });
    });
    light(&["continuumEvenParticles"], next.reseed != new.reseed);
    crate::option_row::check(ui, "Even Particles", &mut next.reseed).on_hover_text(
        "Refills the liquid where particles ran thin, thins out crowds and \
             keeps thin splashing sheets from tearing early",
    );
    light(
        &["continuumSurfaceTension"],
        next.surface_tension != new.surface_tension,
    );
    crate::option_row::field_row(ui, "Surface Tension", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.surface_tension)
                .speed(0.001)
                .range(0.0..=MAX_SURFACE_TENSION)
                .max_decimals(4)
                .suffix(" N/m"),
        )
        .on_hover_text("Pulls drops round and holds thin streams together; water is 0.073");
    });
    thickness_rows(ui, next, light);
    light(
        &["continuumNarrowBand"],
        next.narrow_band != new.narrow_band,
    );
    crate::option_row::field_row(ui, "Narrow Band", |ui| {
        let mut band = f64::from(next.narrow_band);
        ui.add(
            crate::numeric_tab::DragValue::new(&mut band)
                .speed(0.1)
                .range(0.0..=f64::from(MAX_NARROW_BAND))
                .max_decimals(0),
        )
        .on_hover_text(
            "Voxels of particles under the surface; deeper liquid stays on the \
             grid, far cheaper for big bodies of water. 0 is off",
        );
        next.narrow_band = narrow_band(next.narrow_band, band);
    });
    light(
        &["continuumMaxSubsteps"],
        next.max_substeps != new.max_substeps,
    );
    crate::option_row::field_row(ui, "Max Substeps", |ui| {
        let mut most = f64::from(next.max_substeps);
        ui.add(
            crate::numeric_tab::DragValue::new(&mut most)
                .speed(0.1)
                .range(1.0..=f64::from(MAX_SUBSTEPS))
                .max_decimals(0),
        )
        .on_hover_text(
            "The most steps per frame, however fast the liquid: fewer is \
             faster, more is finer",
        );
        next.max_substeps = most.round() as u32;
    });
    light(&["continuumCfl"], next.cfl != new.cfl);
    crate::option_row::field_row(ui, "CFL Number", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.cfl)
                .speed(0.1)
                .range(MIN_CFL..=MAX_CFL)
                .max_decimals(2),
        )
        .on_hover_text(
            "Fast liquid takes more steps, up to Max Substeps: none moves it \
             further than this many voxels. Higher is faster and coarser",
        );
    });
    light(&["continuumNoSlip"], next.no_slip != new.no_slip);
    crate::option_row::check(ui, "Sticky Walls", &mut next.no_slip)
        .on_hover_text("The liquid sticks to bodies instead of sliding along them");
    if !next.grow {
        light(&["continuumOpenTop"], next.open_top != new.open_top);
        crate::option_row::check(ui, "Open Top", &mut next.open_top)
            .on_hover_text("Liquid that leaves through the domain's top is gone");
    }
}

/// The band a drag left: whole voxels, and 1 (too thin to find the
/// surface in) jumps on to 2 going up and back to 0 going down.
fn narrow_band(old: u32, dragged: f64) -> u32 {
    match dragged.round().clamp(0.0, f64::from(MAX_NARROW_BAND)) as u32 {
        1 if old == 0 => 2,
        1 => 0,
        v => v,
    }
}

/// The Preset dropdown: the preset whose values the body has, or Custom.
/// Returns the preset picked this frame.
fn preset_row(ui: &mut Ui, id: u64, shown: &ContinuumSettings) -> Option<&'static ContinuumPreset> {
    let matches = |p: &ContinuumPreset| {
        let mut with = shown.clone();
        p.apply(&mut with);
        with.resolved() == *shown
    };
    let current = CONTINUUM_PRESETS
        .iter()
        .find(|p| matches(p))
        .map_or(CUSTOM, |p| p.label);
    let row = crate::option_row::dropdown(
        ui,
        &format!("continuum-preset-{id}"),
        "Preset",
        current,
        |ui| {
            let mut picked = None;
            let mut kind = None;
            for p in CONTINUUM_PRESETS {
                if kind.is_some_and(|k| k != p.kind) {
                    ui.separator();
                }
                kind = Some(p.kind);
                if ui.selectable_label(p.label == current, p.label).clicked() {
                    picked = Some(p);
                }
            }
            picked
        },
    );
    row.response
        .on_hover_text("Fills in the type and the material values; every value stays editable");
    row.inner
}

/// The one setting the tab changed this frame, as an edit.
pub(crate) fn continuum_change(
    old: &ContinuumSettings,
    new: &ContinuumSettings,
) -> Option<ContinuumEdit> {
    let domain = |c: &ContinuumSettings| c.domain_min.zip(c.domain_max);
    let edits = [
        (old.enabled != new.enabled).then_some(ContinuumEdit::Enabled(new.enabled)),
        (old.solver != new.solver).then_some(ContinuumEdit::Solver(new.solver)),
        (old.kind != new.kind).then_some(ContinuumEdit::Kind(new.kind)),
        (old.resolution != new.resolution).then_some(ContinuumEdit::Resolution(new.resolution)),
        (old.velocity != new.velocity).then_some(ContinuumEdit::Velocity(new.velocity)),
        (old.gravity_scale != new.gravity_scale)
            .then_some(ContinuumEdit::GravityScale(new.gravity_scale)),
        (domain(old) != domain(new)).then_some(ContinuumEdit::Domain(domain(new))),
        (old.domain_margin != new.domain_margin)
            .then_some(ContinuumEdit::DomainMargin(new.domain_margin)),
        (old.grow != new.grow).then_some(ContinuumEdit::Grow(new.grow)),
        (old.collide != new.collide).then_some(ContinuumEdit::Collide(new.collide)),
        (old.push_bodies != new.push_bodies).then_some(ContinuumEdit::PushBodies(new.push_bodies)),
        (old.friction != new.friction).then_some(ContinuumEdit::Friction(new.friction)),
        (old.friction_angle != new.friction_angle)
            .then_some(ContinuumEdit::FrictionAngle(new.friction_angle)),
        (old.cohesion != new.cohesion).then_some(ContinuumEdit::Cohesion(new.cohesion)),
        (old.stiffness != new.stiffness).then_some(ContinuumEdit::Stiffness(new.stiffness)),
        (old.density != new.density).then_some(ContinuumEdit::Density(new.density)),
        (old.viscosity != new.viscosity).then_some(ContinuumEdit::Viscosity(new.viscosity)),
        (old.poisson_ratio != new.poisson_ratio)
            .then_some(ContinuumEdit::PoissonRatio(new.poisson_ratio)),
        (old.critical_compression != new.critical_compression)
            .then_some(ContinuumEdit::CriticalCompression(new.critical_compression)),
        (old.critical_stretch != new.critical_stretch)
            .then_some(ContinuumEdit::CriticalStretch(new.critical_stretch)),
        (old.hardening != new.hardening).then_some(ContinuumEdit::Hardening(new.hardening)),
        (old.bulk_modulus != new.bulk_modulus)
            .then_some(ContinuumEdit::BulkModulus(new.bulk_modulus)),
        (old.flip_ratio != new.flip_ratio).then_some(ContinuumEdit::FlipRatio(new.flip_ratio)),
        (old.no_slip != new.no_slip).then_some(ContinuumEdit::NoSlip(new.no_slip)),
        (old.open_top != new.open_top).then_some(ContinuumEdit::OpenTop(new.open_top)),
        (old.apic != new.apic).then_some(ContinuumEdit::Apic(new.apic)),
        (old.reseed != new.reseed).then_some(ContinuumEdit::Reseed(new.reseed)),
        (old.surface_tension != new.surface_tension)
            .then_some(ContinuumEdit::SurfaceTension(new.surface_tension)),
        (old.liquid_viscosity != new.liquid_viscosity)
            .then_some(ContinuumEdit::LiquidViscosity(new.liquid_viscosity)),
        (old.liquid_density != new.liquid_density)
            .then_some(ContinuumEdit::LiquidDensity(new.liquid_density)),
        (old.interface_tension != new.interface_tension)
            .then_some(ContinuumEdit::InterfaceTension(new.interface_tension)),
        (old.separation != new.separation).then_some(ContinuumEdit::Separation(new.separation)),
        (old.keep_full != new.keep_full).then_some(ContinuumEdit::KeepFull(new.keep_full)),
        (old.keep_full_start != new.keep_full_start)
            .then_some(ContinuumEdit::KeepFullStart(new.keep_full_start)),
        (old.keep_full_end != new.keep_full_end)
            .then_some(ContinuumEdit::KeepFullEnd(new.keep_full_end)),
        (old.narrow_band != new.narrow_band).then_some(ContinuumEdit::NarrowBand(new.narrow_band)),
        (old.max_substeps != new.max_substeps)
            .then_some(ContinuumEdit::MaxSubsteps(new.max_substeps)),
        (old.cfl != new.cfl).then_some(ContinuumEdit::Cfl(new.cfl)),
        (old.method != new.method).then_some(ContinuumEdit::Method(new.method)),
        (old.iterations != new.iterations).then_some(ContinuumEdit::Iterations(new.iterations)),
        (old.fill_mesh != new.fill_mesh).then_some(ContinuumEdit::FillMesh(new.fill_mesh)),
        (old.take_from != new.take_from).then_some(ContinuumEdit::TakeFrom(new.take_from)),
        (old.take_by != new.take_by).then_some(ContinuumEdit::TakeBy(new.take_by.clone())),
        (old.values.get(SLEEP) != new.values.get(SLEEP))
            .then(|| ContinuumEdit::Value(SLEEP.into(), new.values.get(SLEEP).copied())),
        super::physics_color_by_ui::change(&old.color_by, &new.color_by).map(ContinuumEdit::Color),
    ];
    edits
        .into_iter()
        .flatten()
        .next()
        .or_else(|| super::physics_continua_melting_ui::melting_change(old, new))
}

#[cfg(test)]
mod tests {
    use super::{MAX_NARROW_BAND, narrow_band};

    #[test]
    fn a_dragged_narrow_band_skips_one() {
        assert_eq!(narrow_band(0, 0.6), 2, "on from off");
        assert_eq!(narrow_band(2, 1.4), 0, "off from on");
        assert_eq!(narrow_band(2, 3.2), 3);
        assert_eq!(narrow_band(3, 99.0), MAX_NARROW_BAND);
    }
}
