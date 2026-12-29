//! Smoke and fire in the app (physics stage 9, app side): the Smoke Domain
//! tab of a domain (a VDB Volume item, whose Volume tab still sets how the
//! smoke looks) and the Smoke Source tab of a source. The simulated smoke
//! shows through the volume like any VDB cache, so there is nothing extra
//! to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Smoke)`, the
//! same operations `operandi.physics.smoke.*` run (UIC-225). Labels and
//! defaults are provisional (PHYS-Q21).
use crate::physics_continua_ui::estimate_row;
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_estimate;
use operandi_core::physics_smoke::{
    BurnMode, DomainEdit, MAX_CFL, MAX_SUBSTEPS, MAX_VOXEL_SIZE, MIN_CFL, MIN_VOXEL_SIZE,
    SmokeDomain, SmokeSource, SourceEdit,
};
use operandi_core::physics_smoke_commands::SmokeCommand;

/// The Properties tab of a Smoke Domain.
pub(crate) const DOMAIN_TAB: &str = "Smoke Domain";
/// The Properties tab of a smoke source.
pub(crate) const SOURCE_TAB: &str = "Smoke Source";

impl Operandi {
    /// The Smoke Domain tab (UIC-100..124 rows).
    pub(crate) fn smoke_domain_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.smoke_domain().cloned() else {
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
        crate::form::rows::section(ui, "Domain", false, |ui| {
            domain_rows(ui, item.id, &mut next, &solvers, &light);
            let estimate = physics_estimate::smoke(&self.editor.scene, &item);
            estimate_row(ui, estimate, "Voxel Size");
        });
        crate::form::rows::section(ui, "Air", false, |ui| air_rows(ui, &mut next, &light));
        crate::form::rows::section(ui, "Fire", false, |ui| {
            fire_rows(ui, item.id, &mut next, &light)
        });
        let [x, y, z] = next.dims();
        ui.weak(format!("{x} × {y} × {z} voxels"));
        if crate::option_row::button(ui, "Export VDB Sequence…")
            .on_hover_text("Write every simulated frame as .vdb files for other programs")
            .clicked()
        {
            self.choose(
                crate::file_chooser::Choose::Folder {
                    // The project's cache folder, else the panel's own.
                    folder: self
                        .project_folder(crate::project_files::CACHE)
                        .unwrap_or_default(),
                    title: "Choose the folder for the .vdb files",
                },
                crate::file_chooser::Purpose::SmokeExport(item.id),
            );
            return;
        }
        if crate::option_row::button(ui, "Remove Smoke").clicked() {
            self.run(Command::Physics(PhysicsCommand::Smoke(
                SmokeCommand::Remove {
                    items: self.editor.scene.picked_items(),
                },
            )));
            return;
        }
        if let Some(edit) = domain_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Smoke(
                SmokeCommand::EditDomain {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        self.smoke_problems(ui, &item);
    }

    /// The Smoke Source tab.
    pub(crate) fn smoke_source_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.smoke_source().cloned() else {
            return;
        };
        let domains: Vec<(Option<u64>, String)> = std::iter::once((None, "Every Domain".into()))
            .chain(
                self.editor
                    .scene
                    .smoke_domains()
                    .map(|d| (Some(d.id), d.name.clone())),
            )
            .collect();
        let scene = &self.editor.scene;
        let emitters: Vec<(Option<u64>, String)> = std::iter::once((None, "Itself".into()))
            .chain(
                (scene.items.iter())
                    .filter(|i| i.id != item.id && i.can_emit_smoke())
                    .map(|i| (Some(i.id), i.name.clone())),
            )
            .collect();
        // A shell around a cloth or a mesh, a ball around anything else.
        let shell = match old.emit_from.and_then(|id| scene.item(id)) {
            Some(from) if from.cloth().is_some() => true,
            Some(from) if from.physics_body().is_some() => item.is_mesh(),
            Some(_) => false,
            None => item.is_mesh(),
        };
        let mut next = old.clone();
        // UIC-112: each row that is a channel shows its key light
        // (physics/*_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Source", false, |ui| {
            source_rows(ui, item.id, shell, &mut next, &domains, &light);
        });
        let mut typing = None;
        crate::form::rows::section(ui, "Emit From", false, |ui| {
            typing = emit_from_rows(ui, item.id, &mut next, &emitters, &light);
        });
        if let Some(field) = typing {
            self.text_editors.insert(field);
        }
        if crate::option_row::button(ui, "Remove Smoke").clicked() {
            self.run(Command::Physics(PhysicsCommand::Smoke(
                SmokeCommand::Remove {
                    items: self.editor.scene.picked_items(),
                },
            )));
            return;
        }
        if let Some(edit) = source_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Smoke(
                SmokeCommand::EditSource {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        self.smoke_problems(ui, &item);
    }

    /// Export VDB Sequence's folder was picked.
    /// A Smoke Domain that grows with its smoke, once it shows a simulated
    /// frame: its Size box is then only where the air started, and drawn
    /// as the domain's edge it read as if the smoke were passing through
    /// it. Instead its floor is drawn dashed (when it is a wall), and the
    /// box the shown smoke fills while it is selected. False when the
    /// domain doesn't grow or shows no smoke yet: it draws as a volume.
    pub(crate) fn draw_grown_smoke_domain(
        &self,
        painter: &egui::Painter,
        r: egui::Rect,
        item: &operandi_core::Item,
    ) -> bool {
        let scene = &self.editor.scene;
        let (Some(domain), Some(volume)) = (item.smoke_domain(), item.volume.as_deref()) else {
            return false;
        };
        let Some(file) = scene.smoke_files.get(item.id) else {
            return false;
        };
        if !domain.grow {
            return false;
        }
        let shown = operandi_core::physics_smoke::shown_volume(volume, file);
        let Some(bricks) = self.volumes.peek_simulated(&shown, &shown.file) else {
            return false;
        };
        if !scene.drawn_in_viewport(item.id, self.display.settings.drawing.locators) {
            return true;
        }
        let Ok(world) = scene.world_matrix(item.id) else {
            return true;
        };
        // As `physics_smoke::with_smoke` shows the smoke: at the item's
        // place, unturned, the box scaled instead of the voxels.
        let at = glam::DMat4::from_translation(world.transform_point3(DVec3::ZERO));
        let selected = scene.selection.has_item(item.id);
        let color = if selected {
            crate::theme::viewport::selection()
        } else {
            crate::theme::viewport::locator()
        };
        let stroke = egui::Stroke::new(1.0f32, color);
        if domain.closed_floor {
            let (lo, hi) = domain.scaled(item.transform.scale).local_box();
            let floor = [lo, DVec3::new(hi.x, lo.y, hi.z)];
            self.draw_box_edges(painter, r, floor, at, stroke, true);
        }
        if selected {
            self.draw_box_edges(painter, r, bricks.file_bounds, at, stroke, false);
        }
        true
    }

    pub(crate) fn smoke_export_chosen(&mut self, domain: u64, folder: std::path::PathBuf) {
        self.status = match self.editor.physics_export_smoke(&folder, &[domain]) {
            Ok(n) => format!("Wrote {n} .vdb files to {}", folder.display()),
            Err(e) => e,
        };
    }

    fn smoke_problems(&self, ui: &mut Ui, item: &operandi_core::Item) {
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
}

fn number(
    ui: &mut Ui,
    label: &str,
    value: &mut f64,
    speed: f64,
    range: (f64, f64),
    unit: &str,
    tip: &str,
) {
    crate::option_row::field_row(ui, label, |ui| {
        let r = ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(range.0..=range.1)
                .max_decimals(4)
                .suffix(unit),
        );
        if !tip.is_empty() {
            r.on_hover_text(tip);
        }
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

/// Enable, Solver, Voxel Size, Size, Grow, Substeps, Max Substeps, CFL
/// Number.
fn domain_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut SmokeDomain,
    solvers: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = SmokeDomain::default();
    light(&["smokeEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the domain empty without simulating it");
    let choices: Vec<(Option<u64>, &str)> = solvers.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("smoke-solver-{id}"),
        "Solver",
        &mut next.solver,
        &choices,
    )
    .response
    .on_hover_text("The Dynamics Solver that simulates this smoke");
    light(&["smokeVoxelSize"], next.voxel_size != new.voxel_size);
    distance(
        ui,
        "Voxel Size",
        &mut next.voxel_size,
        (MIN_VOXEL_SIZE, MAX_VOXEL_SIZE),
        "Smaller is finer and much slower: half the size is eight times the voxels",
    );
    light(
        &["smokeSizeX", "smokeSizeY", "smokeSizeZ"],
        next.size != new.size,
    );
    crate::option_row::vector(
        ui,
        "Size",
        &["X", "Y", "Z"],
        "The box: X and Z around the item, Y up from it",
        |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.size[k])
                    .speed(0.01)
                    .range(0.01..=1.0e4)
                    .distance(),
            );
        },
    );
    light(&["smokeGrow"], next.grow != new.grow);
    crate::option_row::check(ui, "Grow", &mut next.grow).on_hover_text(
        "The box grows with the smoke past its open sides; off, smoke that leaves the box is gone",
    );
    light(&["smokeSubsteps"], next.substeps != new.substeps);
    let mut steps = f64::from(next.substeps);
    number(
        ui,
        "Substeps",
        &mut steps,
        1.0,
        (1.0, 64.0),
        "",
        "The fewest steps per frame",
    );
    next.substeps = steps.round() as u32;
    // The fewest steps are never more than the most (as `DomainEdit` has it).
    next.max_substeps = next.max_substeps.max(next.substeps);
    light(&["smokeMaxSubsteps"], next.max_substeps != new.max_substeps);
    let mut most = f64::from(next.max_substeps);
    number(
        ui,
        "Max Substeps",
        &mut most,
        1.0,
        (1.0, f64::from(MAX_SUBSTEPS)),
        "",
        "The most steps per frame, however fast the air: fewer is faster, more is finer",
    );
    next.max_substeps = most.round() as u32;
    next.substeps = next.substeps.min(next.max_substeps);
    light(&["smokeCfl"], next.cfl != new.cfl);
    number(
        ui,
        "CFL Number",
        &mut next.cfl,
        0.1,
        (MIN_CFL, MAX_CFL),
        "",
        "Fast air takes more steps, up to Max Substeps: none moves it further \
         than this many voxels. Higher is faster and coarser",
    );
}

/// Buoyancy, Weight, Fade, Cooling, Swirl, Collide, Closed Floor.
fn air_rows(ui: &mut Ui, next: &mut SmokeDomain, light: RowLights) {
    let new = SmokeDomain::default();
    light(&["smokeBuoyancy"], next.buoyancy != new.buoyancy);
    number(
        ui,
        "Buoyancy",
        &mut next.buoyancy,
        0.001,
        (-10.0, 10.0),
        "",
        "How fast hot air rises (m/s² per kelvin)",
    );
    light(&["smokeWeight"], next.weight != new.weight);
    number(
        ui,
        "Weight",
        &mut next.weight,
        0.01,
        (-100.0, 100.0),
        "",
        "How much thick smoke sinks",
    );
    light(&["smokeFade"], next.fade != new.fade);
    number(
        ui,
        "Fade",
        &mut next.fade,
        0.01,
        (0.0, 100.0),
        " /s",
        "Share of the smoke lost per second",
    );
    light(&["smokeCooling"], next.cooling != new.cooling);
    number(
        ui,
        "Cooling",
        &mut next.cooling,
        0.01,
        (0.0, 100.0),
        " /s",
        "Share of the heat lost per second",
    );
    light(&["smokeSwirl"], next.swirl != new.swirl);
    number(
        ui,
        "Swirl",
        &mut next.swirl,
        0.01,
        (0.0, 100.0),
        "",
        "How much small curls are kept",
    );
    light(&["smokeCollide"], next.collide != new.collide);
    crate::option_row::check(ui, "Collide", &mut next.collide).on_hover_text(
        "Rigid bodies, cloth, particles, sand and liquid block the smoke and push it",
    );
    light(&["smokeClosedFloor"], next.closed_floor != new.closed_floor);
    crate::option_row::check(ui, "Closed Floor", &mut next.closed_floor)
        .on_hover_text("The floor is a wall the smoke spreads along; the other sides are open");
}

/// Ignition, Burn Mode, Burn Rate, Flame Heat, Flame Smoke, Expansion.
fn fire_rows(ui: &mut Ui, id: u64, next: &mut SmokeDomain, light: RowLights) {
    let new = SmokeDomain::default();
    light(&["smokeIgnition"], next.ignition != new.ignition);
    number(
        ui,
        "Ignition",
        &mut next.ignition,
        1.0,
        (0.0, 1.0e5),
        " K",
        "Fuel this much hotter than the air catches fire",
    );
    let modes: Vec<(BurnMode, &str)> = BurnMode::ALL.iter().map(|m| (*m, m.label())).collect();
    light(&["smokeBurnMode"], next.burn_mode != new.burn_mode);
    crate::option_row::choice(
        ui,
        &format!("smoke-burn-mode-{id}"),
        "Burn Mode",
        &mut next.burn_mode,
        &modes,
    )
    .response
    .on_hover_text(
        "Share of Fuel: Burn Rate is the share of the fuel that burns a second, so the \
         flame trails off its source and dims towards its tip. Fixed Amount: Burn Rate \
         units a second until none is left, how fires burned before this setting",
    );
    light(&["smokeBurnRate"], next.burn_rate != new.burn_rate);
    let rate_tip = match next.burn_mode {
        BurnMode::Proportional => "Share of the fuel burned per second",
        BurnMode::Fixed => "Fuel burned per second",
    };
    number(
        ui,
        "Burn Rate",
        &mut next.burn_rate,
        0.01,
        (0.0, 1.0e3),
        " /s",
        rate_tip,
    );
    light(&["smokeFlameHeat"], next.flame_heat != new.flame_heat);
    number(
        ui,
        "Flame Heat",
        &mut next.flame_heat,
        1.0,
        (0.0, 1.0e5),
        " K",
        "Heat from each unit of fuel burned",
    );
    light(&["smokeFlameSmoke"], next.flame_smoke != new.flame_smoke);
    number(
        ui,
        "Flame Smoke",
        &mut next.flame_smoke,
        0.01,
        (0.0, 1.0e3),
        "",
        "Smoke left by each unit of fuel burned",
    );
    light(&["smokeExpansion"], next.expansion != new.expansion);
    number(
        ui,
        "Expansion",
        &mut next.expansion,
        0.01,
        (0.0, operandi_core::physics_smoke::MAX_EXPANSION),
        "",
        "Gas made by each unit of fuel burned: the fire swells, pushes the air around it away and folds at its edge. 0 burns without swelling",
    );
    light(&["smokeRichLimit"], next.rich_limit != new.rich_limit);
    number(
        ui,
        "Rich Limit",
        &mut next.rich_limit,
        0.01,
        (0.0, operandi_core::physics_smoke::MAX_RICH_LIMIT),
        "",
        "Fuel this thick has no air left to burn with, so a rich fire burns only where the air mixes in: a thin, folded sheet around its fuel, like a real flame. Set it below the fuel in the fire's core; if the fire doesn't catch, raise it. 0 burns fuel wherever it is hot enough",
    );
    light(&["smokeFlameLife"], next.flame_life != new.flame_life);
    number(
        ui,
        "Flame Life",
        &mut next.flame_life,
        0.005,
        (0.0, operandi_core::physics_smoke::MAX_FLAME_LIFE),
        " s",
        "Seconds the flame lasts once fuel burns: the air carries it on and it fades, so a thin burning sheet shows as tongues and folds of flame. A few hundredths of a second for a match or candle, more for a big fire. 0 shows the flame only where fuel burns",
    );
    light(&["smokeFlameSpeed"], next.flame_speed != new.flame_speed);
    number(
        ui,
        "Flame Speed",
        &mut next.flame_speed,
        0.01,
        (0.0, operandi_core::physics_smoke::MAX_FLAME_SPEED),
        " m/s",
        "How fast the flame moves on through fuel beside it: it heats the fuel next to it until that catches, so a gas layer or a trail of fuel lit at one end burns along. About 0.4 m/s for gas in air, a few cm/s for a slow fuse. 0 lets fuel catch only from the hot air",
    );
}

/// Enable, Domain, Density, Temperature, Fuel, Velocity, Radius or
/// Thickness, Start, End.
/// Emit From, Inherit Motion and Emit by Value.
/// Gives the Emit by Value field's id, for the shortcuts to leave it be.
fn emit_from_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut SmokeSource,
    items: &[(Option<u64>, String)],
    light: RowLights,
) -> Option<egui::Id> {
    let new = SmokeSource::default();
    let choices: Vec<(Option<u64>, &str)> = items.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("smoke-emit-from-{id}"),
        "Emit From",
        &mut next.emit_from,
        &choices,
    )
    .response
    .on_hover_text(
        "A simulated item it emits from as it moves: particles, a Material Body, a cloth or a rigid body",
    );
    let why = crate::unavailable::unless(
        next.emit_from.is_some(),
        "Choose an item in Emit From first",
    );
    let mut field = None;
    ui.gated_ui(why, |ui| {
        light(&["smokeSourceInherit"], next.inherit != new.inherit);
        number(
            ui,
            "Inherit Motion",
            &mut next.inherit,
            0.01,
            (0.0, 1.0),
            "",
            "How much of the motion of what it emits from the air takes (0 to 1)",
        );
        field = Some(by_value_row(ui, id, next));
    });
    field
}

/// Width of the Emit by Value name field, points.
const VALUE_NAME_WIDTH: f32 = 120.;

/// Emit by Value: a simulation value's name, committed with Enter; empty
/// emits from every particle or point alike.
fn by_value_row(ui: &mut Ui, id: u64, next: &mut SmokeSource) -> egui::Id {
    let key = egui::Id::new(("smoke-by-value", id));
    let shown = next.by_value.clone().unwrap_or_default();
    let mut text: String = ui.data_mut(|d| d.get_temp(key).unwrap_or(shown));
    let mut field = key;
    crate::option_row::row(ui, "Emit by Value", |ui| {
        let r = ui.add(
            crate::controls::field_edit::singleline(&mut text)
                .desired_width(VALUE_NAME_WIDTH)
                .hint_text("all alike"),
        );
        crate::numeric_tab::register(ui, &r, Some(&text));
        field = r.id;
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
        "A simulation value (0 to 1) that says how much each particle or point emits, \
         for example fire set by a rule; empty emits from all alike",
    );
    field
}

/// `shell`: Thickness (a mesh's or a cloth's surface) instead of Radius.
fn source_rows(
    ui: &mut Ui,
    id: u64,
    shell: bool,
    next: &mut SmokeSource,
    domains: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = SmokeSource::default();
    light(&["smokeSourceEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled);
    let choices: Vec<(Option<u64>, &str)> = domains.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("smoke-domain-{id}"),
        "Domain",
        &mut next.domain,
        &choices,
    )
    .response
    .on_hover_text("The Smoke Domain it fills");
    light(&["smokeSourceDensity"], next.density != new.density);
    number(
        ui,
        "Density",
        &mut next.density,
        0.01,
        (0.0, 1.0e4),
        " /s",
        "Smoke added per second",
    );
    light(
        &["smokeSourceTemperature"],
        next.temperature != new.temperature,
    );
    number(
        ui,
        "Temperature",
        &mut next.temperature,
        1.0,
        (0.0, 1.0e5),
        " K",
        "How much hotter than the air it makes it",
    );
    light(&["smokeSourceFuel"], next.fuel != new.fuel);
    number(
        ui,
        "Fuel",
        &mut next.fuel,
        0.01,
        (0.0, 1.0e4),
        " /s",
        "Fuel added per second; it burns once hot enough",
    );
    light(
        &[
            "smokeSourceVelocityX",
            "smokeSourceVelocityY",
            "smokeSourceVelocityZ",
        ],
        next.velocity != new.velocity,
    );
    crate::option_row::vector(
        ui,
        "Velocity",
        &["X", "Y", "Z"],
        "m/s it blows at, in the item's own axes (world axes when it emits from points or a cloth)",
        |ui, k| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.velocity[k])
                    .speed(0.01)
                    .max_decimals(3)
                    .suffix(" m/s"),
            );
        },
    );
    if shell {
        light(&["smokeSourceThickness"], next.thickness != new.thickness);
        distance(
            ui,
            "Thickness",
            &mut next.thickness,
            (0.001, 1.0e3),
            "How thick the shell around the mesh's or cloth's surface is",
        );
    } else {
        light(&["smokeSourceRadius"], next.radius != new.radius);
        distance(
            ui,
            "Radius",
            &mut next.radius,
            (0.001, 1.0e3),
            "The ball it emits from, or the ball around each point it emits from",
        );
    }
    frame_row(ui, "Start", &mut next.start);
    frame_row(ui, "End", &mut next.end);
}

/// A frame, or Auto (from the start / to the end).
pub(crate) fn frame_row(ui: &mut Ui, label: &str, value: &mut Option<i32>) {
    crate::option_row::field_row(ui, label, |ui| {
        let mut auto = value.is_none();
        if ui.checkbox(&mut auto, "Auto").changed() {
            *value = if auto { None } else { Some(0) };
        }
        if let Some(f) = value.as_mut() {
            ui.add(crate::numeric_tab::DragValue::new(f).speed(0.2));
        }
    });
}

fn domain_change(old: &SmokeDomain, new: &SmokeDomain) -> Option<DomainEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(DomainEdit::Enabled(new.enabled)),
        (old.solver != new.solver).then_some(DomainEdit::Solver(new.solver)),
        (old.voxel_size != new.voxel_size).then_some(DomainEdit::VoxelSize(new.voxel_size)),
        (old.size != new.size).then_some(DomainEdit::Size(new.size)),
        (old.substeps != new.substeps).then_some(DomainEdit::Substeps(new.substeps)),
        (old.max_substeps != new.max_substeps).then_some(DomainEdit::MaxSubsteps(new.max_substeps)),
        (old.cfl != new.cfl).then_some(DomainEdit::Cfl(new.cfl)),
        (old.buoyancy != new.buoyancy).then_some(DomainEdit::Buoyancy(new.buoyancy)),
        (old.weight != new.weight).then_some(DomainEdit::Weight(new.weight)),
        (old.fade != new.fade).then_some(DomainEdit::Fade(new.fade)),
        (old.cooling != new.cooling).then_some(DomainEdit::Cooling(new.cooling)),
        (old.swirl != new.swirl).then_some(DomainEdit::Swirl(new.swirl)),
        (old.collide != new.collide).then_some(DomainEdit::Collide(new.collide)),
        (old.grow != new.grow).then_some(DomainEdit::Grow(new.grow)),
        (old.closed_floor != new.closed_floor).then_some(DomainEdit::ClosedFloor(new.closed_floor)),
        (old.ignition != new.ignition).then_some(DomainEdit::Ignition(new.ignition)),
        (old.burn_rate != new.burn_rate).then_some(DomainEdit::BurnRate(new.burn_rate)),
        (old.flame_heat != new.flame_heat).then_some(DomainEdit::FlameHeat(new.flame_heat)),
        (old.flame_smoke != new.flame_smoke).then_some(DomainEdit::FlameSmoke(new.flame_smoke)),
        (old.expansion != new.expansion).then_some(DomainEdit::Expansion(new.expansion)),
        (old.burn_mode != new.burn_mode).then_some(DomainEdit::BurnMode(new.burn_mode)),
        (old.rich_limit != new.rich_limit).then_some(DomainEdit::RichLimit(new.rich_limit)),
        (old.flame_life != new.flame_life).then_some(DomainEdit::FlameLife(new.flame_life)),
        (old.flame_speed != new.flame_speed).then_some(DomainEdit::FlameSpeed(new.flame_speed)),
    ];
    edits.into_iter().flatten().next()
}

fn source_change(old: &SmokeSource, new: &SmokeSource) -> Option<SourceEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(SourceEdit::Enabled(new.enabled)),
        (old.domain != new.domain).then_some(SourceEdit::Domain(new.domain)),
        (old.density != new.density).then_some(SourceEdit::Density(new.density)),
        (old.temperature != new.temperature).then_some(SourceEdit::Temperature(new.temperature)),
        (old.fuel != new.fuel).then_some(SourceEdit::Fuel(new.fuel)),
        (old.velocity != new.velocity).then_some(SourceEdit::Velocity(new.velocity)),
        (old.radius != new.radius).then_some(SourceEdit::Radius(new.radius)),
        (old.thickness != new.thickness).then_some(SourceEdit::Thickness(new.thickness)),
        (old.start != new.start).then_some(SourceEdit::Start(new.start)),
        (old.end != new.end).then_some(SourceEdit::End(new.end)),
        (old.emit_from != new.emit_from).then_some(SourceEdit::EmitFrom(new.emit_from)),
        (old.inherit != new.inherit).then_some(SourceEdit::Inherit(new.inherit)),
        (old.by_value != new.by_value).then_some(SourceEdit::ByValue(new.by_value.clone())),
    ];
    edits.into_iter().flatten().next()
}
