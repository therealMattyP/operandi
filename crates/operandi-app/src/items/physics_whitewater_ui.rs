//! Whitewater in the app: the Whitewater tab of a Whitewater item, and
//! Add Whitewater on a liquid's Material Body tab. The spray, foam and
//! bubbles themselves show through the evaluated scene as points, like a
//! liquid's particles, so there is nothing extra to draw.
//!
//! Every edit goes through `Command::Physics(PhysicsCommand::Whitewater)`,
//! the same operations `operandi.physics.whitewater.*` run (UIC-225).
//! Whitewater goes beyond the handoff spec: labels, layout and defaults
//! are provisional (PHYS-Q27).
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_whitewater::{
    BUOYANCY_LIMIT, DRAG_LIMIT, LIFETIME_LIMIT, PARTICLE_LIMIT, RATE_LIMIT, SHARPNESS_LIMIT,
    SIZE_LIMIT, SPEED_LIMIT, Whitewater, WhitewaterEdit,
};
use operandi_core::physics_whitewater_commands::WhitewaterCommand;

/// The Properties tab of a Whitewater item.
pub(crate) const WHITEWATER_TAB: &str = "Whitewater";
const NOT_LIQUID: &str = "Only a liquid makes whitewater";

impl Operandi {
    /// The Whitewater tab (UIC-100..124 rows).
    pub(crate) fn whitewater_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.whitewater().cloned() else {
            return;
        };
        let scene = &self.editor.scene;
        let mut liquids: Vec<(Option<u64>, String)> = (scene.items.iter())
            .filter(|i| i.can_make_whitewater())
            .map(|i| (Some(i.id), i.name.clone()))
            .collect();
        if !liquids.iter().any(|(id, _)| *id == old.source) {
            liquids.insert(0, (old.source, "(none)".into()));
        }
        let mut next = old.clone();
        crate::form::rows::section(ui, "Whitewater", false, |ui| {
            source_rows(ui, item.id, &mut next, &liquids);
        });
        crate::form::rows::section(ui, "Where It Forms", false, |ui| {
            forming_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Behaviour", false, |ui| {
            behaviour_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Amount", false, |ui| {
            amount_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Look", false, |ui| {
            look_rows(ui, &mut next);
        });
        crate::form::rows::section(ui, "Display", false, |ui| {
            super::physics_color_by_ui::rows(
                ui,
                egui::Id::new(("whitewater color by", item.id)),
                &mut next.color_by,
            );
        });
        if let Some(edit) = whitewater_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Whitewater(
                WhitewaterCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        let scene = &self.editor.scene;
        if let Some(why) = scene.whitewater_problem(item.id) {
            ui.colored_label(ui.visuals().error_fg_color, why);
        } else if let Some(shown) = scene.particle_points.get(item.id) {
            ui.label(shown_line(shown.data.len()));
        }
    }

    /// The Add Whitewater button on the Material Body tab: greyed, with
    /// the reason, on anything but a liquid.
    pub(crate) fn add_whitewater_button(&mut self, ui: &mut Ui, liquid: bool) {
        use crate::unavailable::Gate;
        let button = |ui: &mut Ui| {
            crate::option_row::button(ui, "Add Whitewater")
                .on_hover_text(
                    "Add spray, foam and bubbles made where this liquid traps air, breaks at a crest or runs fast",
                )
                .clicked()
        };
        if ui.gated_ui((!liquid).then_some(NOT_LIQUID), button).inner {
            self.run(Command::Physics(PhysicsCommand::Whitewater(
                WhitewaterCommand::Add {
                    liquids: self.editor.scene.picked_items(),
                },
            )));
        }
    }
}

/// What the tab says about the frame shown: how much whitewater it holds.
pub(crate) fn shown_line(particles: usize) -> String {
    match particles {
        0 => "No whitewater at this frame".into(),
        1 => "1 particle at this frame".into(),
        n => format!("{n} particles at this frame"),
    }
}

/// Add Whitewater's answer (UIC-03): greyed, with the reason, without
/// the `physics` feature or when no liquid is selected
/// (`physics_ui::physics_answers` calls it).
pub(crate) fn whitewater_answers(r: &mut crate::command_handlers::Commands) {
    use operandi_core::command_runtime::CommandState;
    r.answer("operandi.physics.whitewater.add", |a, _| {
        let scene = &a.editor.scene;
        let any = (scene.picked_items().iter())
            .filter_map(|&id| scene.item(id))
            .any(|i| i.can_make_whitewater());
        let why = if !cfg!(feature = "physics") {
            Some("This build of Operandi has no physics")
        } else {
            (!any).then_some("Select a liquid")
        };
        CommandState {
            unavailable: why.map(str::to_owned),
            on: false,
            title: None,
        }
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

/// One number row: `speed` is how much a drag changes it, `unit` what
/// follows the number.
fn number(ui: &mut Ui, label: &str, value: &mut f64, (speed, most): (f64, f64), unit: &str) {
    crate::option_row::field_row(ui, label, |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(value)
                .speed(speed)
                .range(0.0..=most)
                .max_decimals(3)
                .suffix(unit),
        )
        .on_hover_text(tip(label));
    });
}

/// What a row does, by its label.
fn tip(label: &str) -> &'static str {
    match label {
        "Wave Crest Rate" => {
            "Particles a voxel makes a second at a wave crest that is sharp and fast enough"
        }
        "Crest Sharpness From" => {
            "How sharp a crest has to be to make any whitewater (0 is flat water)"
        }
        "Crest Sharpness To" => {
            "From this sharpness on a crest makes all of its rate (about 3 is the edge of a thin sheet)"
        }
        "Trapped Air Rate" => {
            "Particles a voxel makes a second where the liquid runs into itself hard enough"
        }
        "Trapped Air From" => "How hard the liquid has to run into itself to trap any air",
        "Trapped Air To" => "From this on the liquid traps all the air of its rate",
        "Speed From" => "Liquid slower than this makes no whitewater",
        "Speed To" => "Liquid at this speed or faster makes all of it",
        "Foam Lifetime From" => "Seconds the foam of slow liquid lasts",
        "Foam Lifetime To" => "Seconds the foam of fast liquid lasts",
        "Buoyancy" => "How hard bubbles rise: times gravity, against it",
        "Bubble Drag" => "How fast a bubble takes on the liquid's motion: more follows it closer",
        "Spray Drag" => "How fast the air slows spray",
        "Size" => {
            "A new particle's size: 1 shows points and Instancer copies as they are. \
             It is the particle's scale value, which a rule can change"
        }
        "Size Random" => "How much smaller or bigger each particle is, by chance: 0 to 1",
        _ => "",
    }
}

/// Enable, Liquid.
fn source_rows(ui: &mut Ui, id: u64, next: &mut Whitewater, liquids: &[(Option<u64>, String)]) {
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off makes no whitewater; the liquid is simulated as before");
    let liquids: Vec<(Option<u64>, &str)> = liquids.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("whitewater-liquid-{id}"),
        "Liquid",
        &mut next.source,
        &liquids,
    )
    .response
    .on_hover_text("The liquid the spray, foam and bubbles are made from");
}

/// The rates and what switches them on.
fn forming_rows(ui: &mut Ui, next: &mut Whitewater) {
    let (rate, speed) = ((1.0, RATE_LIMIT), (0.01, SPEED_LIMIT));
    number(
        ui,
        "Wave Crest Rate",
        &mut next.wave_crest_rate,
        rate,
        " /s",
    );
    let sharp = (0.01, SHARPNESS_LIMIT);
    number(
        ui,
        "Crest Sharpness From",
        &mut next.wave_crest_range[0],
        sharp,
        "",
    );
    number(
        ui,
        "Crest Sharpness To",
        &mut next.wave_crest_range[1],
        sharp,
        "",
    );
    number(
        ui,
        "Trapped Air Rate",
        &mut next.trapped_air_rate,
        rate,
        " /s",
    );
    number(
        ui,
        "Trapped Air From",
        &mut next.trapped_air_range[0],
        speed,
        " m/s",
    );
    number(
        ui,
        "Trapped Air To",
        &mut next.trapped_air_range[1],
        speed,
        " m/s",
    );
    number(ui, "Speed From", &mut next.speed_range[0], speed, " m/s");
    number(ui, "Speed To", &mut next.speed_range[1], speed, " m/s");
}

/// Foam's lifetime, and how bubbles and spray move.
fn behaviour_rows(ui: &mut Ui, next: &mut Whitewater) {
    let life = (0.01, LIFETIME_LIMIT);
    number(
        ui,
        "Foam Lifetime From",
        &mut next.foam_lifetime[0],
        life,
        " s",
    );
    number(
        ui,
        "Foam Lifetime To",
        &mut next.foam_lifetime[1],
        life,
        " s",
    );
    crate::option_row::field_row(ui, "Buoyancy", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.buoyancy)
                .speed(0.01)
                .range(-BUOYANCY_LIMIT..=BUOYANCY_LIMIT)
                .max_decimals(3)
                .suffix("×"),
        )
        .on_hover_text(tip("Buoyancy"));
    });
    let drag = (0.01, DRAG_LIMIT);
    number(ui, "Bubble Drag", &mut next.bubble_drag, drag, " /s");
    number(ui, "Spray Drag", &mut next.spray_drag, drag, " /s");
}

/// Most Particles, Seed.
fn amount_rows(ui: &mut Ui, next: &mut Whitewater) {
    crate::option_row::field_row(ui, "Most Particles", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.max_particles)
                .speed(1000.0)
                .range(0..=PARTICLE_LIMIT),
        )
        .on_hover_text("No more whitewater is made while this many particles are there");
    });
    crate::option_row::field_row(ui, "Seed", |ui| {
        ui.add(crate::numeric_tab::DragValue::new(&mut next.seed).speed(0.1))
            .on_hover_text("Another seed gives another whitewater of the same kind");
    });
}

/// The kinds a Look switch shows, in `Whitewater::shown` order.
const KIND_NAMES: [&str; 3] = ["Show Spray", "Show Foam", "Show Bubbles"];

/// Size, Size Random, and which kinds the points show.
fn look_rows(ui: &mut Ui, next: &mut Whitewater) {
    number(ui, "Size", &mut next.size, (0.01, SIZE_LIMIT), "");
    crate::option_row::field_row(ui, "Size Random", |ui| {
        ui.add(
            crate::numeric_tab::DragValue::new(&mut next.size_random)
                .speed(0.01)
                .range(0.0..=1.0)
                .max_decimals(3),
        )
        .on_hover_text(tip("Size Random"));
    });
    for (shown, name) in next.shown.iter_mut().zip(KIND_NAMES) {
        crate::option_row::check(ui, name, shown).on_hover_text(
            "Off leaves this kind out of the points, and so out of an Instancer \
             or Particle Surface on them. It is still simulated",
        );
    }
}

/// The one setting the tab changed this frame, as an edit.
fn whitewater_change(old: &Whitewater, new: &Whitewater) -> Option<WhitewaterEdit> {
    use WhitewaterEdit as E;
    let source = match new.source {
        Some(s) if old.source != new.source => Some(E::Source(s)),
        _ => None,
    };
    let end = |a: f64, b: f64, edit: fn(f64) -> E| (a != b).then(|| edit(b));
    let pair = |a: [f64; 2], b: [f64; 2], from: fn(f64) -> E, to: fn(f64) -> E| {
        end(a[0], b[0], from).or_else(|| end(a[1], b[1], to))
    };
    let edits = [
        (old.enabled != new.enabled).then_some(E::Enabled(new.enabled)),
        source,
        end(old.wave_crest_rate, new.wave_crest_rate, E::WaveCrestRate),
        pair(
            old.wave_crest_range,
            new.wave_crest_range,
            E::WaveCrestFrom,
            E::WaveCrestTo,
        ),
        end(
            old.trapped_air_rate,
            new.trapped_air_rate,
            E::TrappedAirRate,
        ),
        pair(
            old.trapped_air_range,
            new.trapped_air_range,
            E::TrappedAirFrom,
            E::TrappedAirTo,
        ),
        pair(old.speed_range, new.speed_range, E::SpeedFrom, E::SpeedTo),
        pair(
            old.foam_lifetime,
            new.foam_lifetime,
            E::FoamLifetimeFrom,
            E::FoamLifetimeTo,
        ),
        end(old.buoyancy, new.buoyancy, E::Buoyancy),
        end(old.bubble_drag, new.bubble_drag, E::BubbleDrag),
        end(old.spray_drag, new.spray_drag, E::SprayDrag),
        (old.max_particles != new.max_particles).then_some(E::MaxParticles(new.max_particles)),
        (old.seed != new.seed).then_some(E::Seed(new.seed)),
        end(old.size, new.size, E::Size),
        end(old.size_random, new.size_random, E::SizeRandom),
        (0..KIND_NAMES.len())
            .find(|&k| old.shown[k] != new.shown[k])
            .map(|k| E::Show(k, new.shown[k])),
        super::physics_color_by_ui::change(&old.color_by, &new.color_by).map(E::Color),
    ];
    edits.into_iter().flatten().next()
}
