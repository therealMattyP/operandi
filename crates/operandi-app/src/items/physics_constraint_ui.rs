//! Physics constraints in the app (physics stage 2, app side): the
//! Dynamics Constraint tab, the constraint commands' answers (UIC-03) and
//! the constraint's viewport drawing: an axis cross at its frame, its free
//! axis drawn long, and dotted lines to its bodies.
//!
//! Every edit goes through `Command::Physics` (`PhysicsCommand::Constraint`),
//! the same operation `operandi.physics.constraint.set` runs (UIC-225).
//! Labels and defaults are provisional (PHYS-Q11).
use crate::physics_force_ui::RowLights;
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_constraint_commands::ConstraintCommand;
use operandi_core::physics_constraints::{ConstraintEdit, ConstraintType, PhysicsConstraint};

use crate::camera_light_ui::Mark;

/// The Properties tab of a Dynamics Constraint item.
pub(crate) const CONSTRAINT_TAB: &str = "Dynamics Constraint";

const FREE_AXIS_ONLY: &str = "Only hinges and sliders have limits and a motor";
const SPRING_ONLY: &str = "Only used by springs";
const LIMITS_OFF: &str = "Turn Limits on first";
const MOTOR_OFF: &str = "Turn Motor on first";
/// How much longer than the cross a hinge or slider's free axis is drawn.
const FREE_AXIS_REACH: f64 = 2.5;

/// The constraint commands' answers (UIC-03): greyed, with the reason,
/// without physics or without the bodies they need.
pub(crate) fn constraint_answers(r: &mut crate::command_handlers::Commands) {
    use operandi_core::command_runtime::CommandState;
    fn state(why: Option<&str>) -> CommandState {
        CommandState {
            unavailable: why.map(str::to_owned),
            on: false,
            title: None,
        }
    }
    fn bodies(a: &Operandi) -> usize {
        let scene = &a.editor.scene;
        scene
            .picked_items()
            .iter()
            .filter_map(|&id| scene.item(id))
            .filter(|i| i.physics_body().is_some())
            .count()
    }
    fn built() -> Option<&'static str> {
        (!cfg!(feature = "physics")).then_some("This build of Operandi has no physics")
    }
    r.answer("operandi.physics.constraint.add", |a, _| {
        state(built().or(match bodies(a) {
            1 | 2 => None,
            0 => Some("Select one physics body (held to the world) or two"),
            _ => Some("Select only one or two physics bodies"),
        }))
    })
    .unwrap_or_else(|e| panic!("{e}"));
    r.answer("operandi.physics.glue", |a, _| {
        state(built().or((bodies(a) < 2).then_some("Select at least two physics bodies")))
    })
    .unwrap_or_else(|e| panic!("{e}"));
}

impl Operandi {
    /// The Dynamics Constraint tab (UIC-100..124 rows).
    pub(crate) fn physics_constraint_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.physics_constraint().cloned() else {
            return;
        };
        let bodies: Vec<(Option<u64>, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| i.physics_body().is_some())
            .map(|i| (Some(i.id), i.name.clone()))
            .collect();
        let mut next = old.clone();
        // UIC-112: each row that is a channel shows its key light
        // (physics/*_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Constraint", false, |ui| {
            joint_rows(ui, item.id, &mut next, &bodies, &light);
        });
        if next.kind == ConstraintType::Custom {
            super::physics_constraint_axes_ui::axes_sections(ui, item.id, &mut next, &light);
        } else {
            crate::form::rows::section(ui, "Limits and Motor", false, |ui| {
                free_axis_rows(ui, &mut next, &light);
            });
        }
        let leads: Vec<(Option<u64>, String)> = std::iter::once((None, "Nothing".to_string()))
            .chain(
                (self.editor.scene.physics_constraints())
                    .filter(|i| i.id != item.id)
                    .map(|i| (Some(i.id), i.name.clone())),
            )
            .collect();
        crate::form::rows::section(ui, "Follow", false, |ui| {
            follow_rows(ui, item.id, &mut next, &leads, &light);
        });
        let at = self
            .editor
            .scene
            .world_matrix(item.id)
            .map_or(DVec3::ZERO, |m| m.transform_point3(DVec3::ZERO));
        crate::form::rows::section(ui, "Spring", false, |ui| {
            spring_rows(ui, &mut next, at, &light);
        });
        crate::form::rows::section(ui, "Breaking", false, |ui| {
            break_rows(ui, &mut next);
        });
        if self.editor.physics_broken_constraints().contains(&item.id) {
            ui.colored_label(theme::error(), "Broken at this frame");
        }
        if let Some(edit) = constraint_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Constraint(
                ConstraintCommand::Edit {
                    items: self.editor.scene.picked_items(),
                    edit,
                },
            )));
        }
        if let Some(solver) = old
            .body_a
            .and_then(|a| self.editor.scene.item(a))
            .and_then(|a| self.editor.scene.solver_of(a))
        {
            let name = format!("{}:", item.name);
            for problem in self.editor.physics_problems(solver) {
                if problem.starts_with(&name) {
                    ui.colored_label(theme::error(), problem);
                }
            }
        }
    }

    /// A Dynamics Constraint's viewport lines: an axis cross at its frame
    /// (a hinge's or slider's X axis drawn long) and dotted lines to its
    /// bodies' centres; a spring's line runs to its far end.
    pub(crate) fn physics_constraint_marks(
        &self,
        item: &operandi_core::Item,
        r: Rect,
        grow: f64,
    ) -> Option<Vec<Mark>> {
        let scene = &self.editor.scene;
        let c = item.physics_constraint()?;
        let world = scene.world_matrix(item.id).ok()?;
        let at = world.transform_point3(DVec3::ZERO);
        let mpp = self.camera.metres_per_pixel(at, r)?;
        let half =
            mpp * operandi_core::camera_light_defaults::GROUP_LOCATOR_GLYPH_POINTS * 0.5 * grow;
        // The cross keeps a constant size on screen whatever the item's scale.
        let (_, turn, _) = world.to_scale_rotation_translation();
        let frame = glam::DMat4::from_rotation_translation(turn, at);
        let mut marks = crate::render::locator_shape_ui::axis_cross_marks(frame, half);
        if c.kind.has_free_axis() || c.kind == ConstraintType::Custom {
            let axis = turn * DVec3::X * half * FREE_AXIS_REACH;
            marks.push(Mark::Axis([at - axis, at + axis], 0));
        }
        let centre = |id: Option<u64>| {
            let id = id?;
            let m = scene.world_matrix(id).ok()?;
            Some(m.transform_point3(DVec3::ZERO))
        };
        if let Some(a) = centre(c.body_a) {
            marks.push(Mark::Dotted([at, a]));
        }
        match (c.kind, centre(c.body_b)) {
            (ConstraintType::Spring, Some(b)) => marks.push(Mark::Line([at, b])),
            (ConstraintType::Spring, None) => marks.push(Mark::Line([at, c.spring_end])),
            (_, Some(b)) => marks.push(Mark::Dotted([at, b])),
            (_, None) => {}
        }
        Some(marks)
    }
}

/// Type, Body A, Body B, Collide Connected, Enabled.
fn joint_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut PhysicsConstraint,
    bodies: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = PhysicsConstraint::default();
    let kinds: Vec<(ConstraintType, &str)> = ConstraintType::ALL
        .into_iter()
        .map(|k| (k, k.label()))
        .collect();
    light(&["constraintType"], next.kind != new.kind);
    crate::option_row::choice(
        ui,
        &format!("constraint-type-{id}"),
        "Type",
        &mut next.kind,
        &kinds,
    )
    .response
    .on_hover_text("Fixed glues; Ball turns freely about a point; Hinge turns about the X axis; Slider slides along it; Spring pulls the bodies together; Bond holds shattered pieces as one until a hit breaks it; Custom sets each of the six axes on its own");
    let a_choices: Vec<(Option<u64>, &str)> =
        bodies.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(
        ui,
        &format!("constraint-a-{id}"),
        "Body A",
        &mut next.body_a,
        &a_choices,
    )
    .response
    .on_hover_text("The body that moves against Body B");
    let b_choices: Vec<(Option<u64>, &str)> = std::iter::once((None, "World"))
        .chain(bodies.iter().map(|(i, n)| (*i, n.as_str())))
        .collect();
    crate::option_row::choice(
        ui,
        &format!("constraint-b-{id}"),
        "Body B",
        &mut next.body_b,
        &b_choices,
    )
    .response
    .on_hover_text("The body A is held to; World holds it in place");
    light(&["constraintCollide"], next.collide != new.collide);
    crate::option_row::check(ui, "Collide Connected", &mut next.collide)
        .on_hover_text("Whether the two joined bodies still collide with each other");
    light(&["constraintEnabled"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enabled", &mut next.enabled)
        .on_hover_text("Whether the constraint holds; key it or set it with a rule to switch it during the simulation");
}

/// Limits, Lower, Upper, Motor, Motor Speed, Motor Strength.
fn free_axis_rows(ui: &mut Ui, next: &mut PhysicsConstraint, light: RowLights) {
    let new = PhysicsConstraint::default();
    let hinge = next.kind == ConstraintType::Hinge;
    ui.gated_ui(
        (!next.kind.has_free_axis()).then_some(FREE_AXIS_ONLY),
        |ui| {
            light(&["constraintLimited"], next.limited != new.limited);
            crate::option_row::check(ui, "Limits", &mut next.limited).on_hover_text(
                "Stop the hinge's turn or the slider's travel between Lower and Upper",
            );
            ui.gated_ui((!next.limited).then_some(LIMITS_OFF), |ui| {
                light(&["constraintLower"], next.lower != new.lower);
                axis_value(ui, "Lower", &mut next.lower, hinge);
                light(&["constraintUpper"], next.upper != new.upper);
                axis_value(ui, "Upper", &mut next.upper, hinge);
            });
            light(&["constraintMotor"], next.motor != new.motor);
            crate::option_row::check(ui, "Motor", &mut next.motor)
                .on_hover_text("Drive the hinge or slider at Motor Speed");
            ui.gated_ui((!next.motor).then_some(MOTOR_OFF), |ui| {
                light(
                    &["constraintMotorSpeed"],
                    next.motor_speed != new.motor_speed,
                );
                crate::option_row::field_row(ui, "Motor Speed", |ui| {
                    if hinge {
                        let mut deg = next.motor_speed.to_degrees();
                        let was = deg;
                        ui.add(
                            crate::numeric_tab::DragValue::new(&mut deg)
                                .speed(1.0)
                                .max_decimals(2)
                                .suffix("°/s"),
                        );
                        if deg != was {
                            next.motor_speed = deg.to_radians();
                        }
                    } else {
                        ui.add(
                            crate::numeric_tab::DragValue::new(&mut next.motor_speed)
                                .speed(0.01)
                                .max_decimals(3)
                                .suffix(" m/s"),
                        );
                    }
                });
                light(
                    &["constraintMotorForce"],
                    next.motor_force != new.motor_force,
                );
                crate::option_row::field_row(ui, "Motor Strength", |ui| {
                    ui.add(
                        crate::numeric_tab::DragValue::new(&mut next.motor_force)
                            .speed(10.0)
                            .range(0.0..=1.0e9)
                            .max_decimals(1)
                            .suffix(if hinge { " N·m" } else { " N" }),
                    )
                    .on_hover_text(
                        "The most torque (hinge) or force (slider) the motor pushes with",
                    );
                });
            });
        },
    );
}

/// A hinge's angle in degrees, or a slider's distance.
fn axis_value(ui: &mut Ui, label: &str, value: &mut f64, hinge: bool) {
    crate::option_row::field_row(ui, label, |ui| {
        if hinge {
            let mut deg = value.to_degrees();
            let was = deg;
            ui.add(
                crate::numeric_tab::DragValue::new(&mut deg)
                    .speed(0.5)
                    .range(-36000.0..=36000.0)
                    .max_decimals(2)
                    .suffix("°"),
            );
            if deg != was {
                *value = deg.to_radians();
            }
        } else {
            ui.add(
                crate::numeric_tab::DragValue::new(value)
                    .speed(0.01)
                    .range(-1.0e4..=1.0e4)
                    .distance(),
            );
        }
    });
}

/// Follows and Ratio: gears, racks and pulleys without teeth or ropes.
fn follow_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut PhysicsConstraint,
    leads: &[(Option<u64>, String)],
    light: RowLights,
) {
    let choices: Vec<(Option<u64>, &str)> = leads.iter().map(|(i, n)| (*i, n.as_str())).collect();
    crate::option_row::choice(ui, &format!("constraint-follow-{id}"), "Follows", &mut next.follow, &choices)
        .response
        .on_hover_text("Another hinge, slider or Custom constraint whose motion this one follows: two hinges are gears or a belt, a slider after a hinge a rack, two sliders a rope over a pulley");
    let new = PhysicsConstraint::default();
    ui.gated_ui(next.follow.is_none().then_some("Pick a constraint to follow first"), |ui| {
        light(&["constraintFollowRatio"], next.follow_ratio != new.follow_ratio);
        crate::option_row::field_row(ui, "Ratio", |ui| {
            ui.add(
                crate::numeric_tab::DragValue::new(&mut next.follow_ratio)
                    .speed(0.01)
                    .range(-1.0e4..=1.0e4)
                    .max_decimals(4),
            )
            .on_hover_text("Its motion per unit of the other's: -1 turns a gear of the same size the other way, -0.5 one twice as big; for a rack, metres per radian (the pinion's radius)");
        });
    });
}

/// Spring End, Rest Length, Stiffness, Damping.
fn spring_rows(ui: &mut Ui, next: &mut PhysicsConstraint, at: DVec3, light: RowLights) {
    let new = PhysicsConstraint::default();
    ui.gated_ui(
        (next.kind != ConstraintType::Spring).then_some(SPRING_ONLY),
        |ui| {
            light(
                &[
                    "constraintSpringEndX",
                    "constraintSpringEndY",
                    "constraintSpringEndZ",
                ],
                next.spring_end != new.spring_end,
            );
            let mut end = next.spring_end.to_array();
            crate::option_row::vector(
                ui,
                "Spring End",
                &["X", "Y", "Z"],
                "Where the spring's far end (on Body B) starts, in world space",
                |ui, k| {
                    ui.add(
                        crate::numeric_tab::DragValue::new(&mut end[k])
                            .speed(0.01)
                            .distance(),
                    );
                },
            );
            next.spring_end = DVec3::from_array(end);
            let mut auto = next.rest_length.is_none();
            crate::option_row::check(ui, "Rest Length: Start Distance", &mut auto)
                .on_hover_text("Rest at the length the spring starts with");
            let start = next.spring_end.distance(at);
            let mut length = next.rest_length.unwrap_or(start);
            ui.gated_ui(auto.then_some("Rests at the start distance"), |ui| {
                crate::option_row::field_row(ui, "Rest Length", |ui| {
                    ui.add(
                        crate::numeric_tab::DragValue::new(&mut length)
                            .speed(0.01)
                            .range(0.0..=1.0e4)
                            .distance(),
                    );
                });
            });
            next.rest_length = (!auto).then_some(length);
            light(&["constraintStiffness"], next.stiffness != new.stiffness);
            crate::option_row::field_row(ui, "Stiffness", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut next.stiffness)
                        .speed(10.0)
                        .range(0.0..=1.0e9)
                        .max_decimals(1)
                        .suffix(" N/m"),
                );
            });
            light(&["constraintDamping"], next.damping != new.damping);
            crate::option_row::field_row(ui, "Damping", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut next.damping)
                        .speed(0.1)
                        .range(0.0..=1.0e9)
                        .max_decimals(2)
                        .suffix(" N·s/m"),
                );
            });
        },
    );
}

/// Breakable, Break Force, Break Torque.
fn break_rows(ui: &mut Ui, next: &mut PhysicsConstraint) {
    for (label, value, unit, start) in [
        ("Break Force", &mut next.break_force, " N", 10_000.0),
        ("Break Torque", &mut next.break_torque, " N·m", 10_000.0),
    ] {
        let mut on = value.is_some();
        crate::option_row::check(ui, &format!("{label}: On"), &mut on)
            .on_hover_text("Break the constraint for good past this much");
        let mut amount = value.unwrap_or(start);
        ui.gated_ui((!on).then_some("Never breaks"), |ui| {
            crate::option_row::field_row(ui, label, |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut amount)
                        .speed(10.0)
                        .range(0.001..=1.0e12)
                        .max_decimals(1)
                        .suffix(unit),
                );
            });
        });
        *value = on.then_some(amount);
    }
}

/// The one setting the panel changed this frame, as an edit.
fn constraint_change(old: &PhysicsConstraint, new: &PhysicsConstraint) -> Option<ConstraintEdit> {
    let edits = [
        (old.kind != new.kind).then_some(ConstraintEdit::Kind(new.kind)),
        (old.body_a != new.body_a).then_some(ConstraintEdit::BodyA(new.body_a)),
        (old.body_b != new.body_b).then_some(ConstraintEdit::BodyB(new.body_b)),
        (old.collide != new.collide).then_some(ConstraintEdit::Collide(new.collide)),
        (old.enabled != new.enabled).then_some(ConstraintEdit::Enabled(new.enabled)),
        (old.follow != new.follow).then_some(ConstraintEdit::Follow(new.follow)),
        (old.follow_ratio != new.follow_ratio && new.follow_ratio != 0.0)
            .then_some(ConstraintEdit::FollowRatio(new.follow_ratio)),
        (old.limited != new.limited).then_some(ConstraintEdit::Limited(new.limited)),
        (old.lower != new.lower).then_some(ConstraintEdit::Lower(new.lower)),
        (old.upper != new.upper).then_some(ConstraintEdit::Upper(new.upper)),
        (old.motor != new.motor).then_some(ConstraintEdit::Motor(new.motor)),
        (old.motor_speed != new.motor_speed).then_some(ConstraintEdit::MotorSpeed(new.motor_speed)),
        (old.motor_force != new.motor_force).then_some(ConstraintEdit::MotorForce(new.motor_force)),
        (old.spring_end != new.spring_end).then_some(ConstraintEdit::SpringEnd(new.spring_end)),
        (old.rest_length != new.rest_length).then_some(ConstraintEdit::RestLength(new.rest_length)),
        (old.stiffness != new.stiffness).then_some(ConstraintEdit::Stiffness(new.stiffness)),
        (old.damping != new.damping).then_some(ConstraintEdit::Damping(new.damping)),
        (old.break_force != new.break_force).then_some(ConstraintEdit::BreakForce(new.break_force)),
        (old.break_torque != new.break_torque)
            .then_some(ConstraintEdit::BreakTorque(new.break_torque)),
    ];
    (edits.into_iter().flatten().next())
        .or_else(|| super::physics_constraint_axes_ui::axes_change(old, new))
}

/// The bond view (physics stage 8c): bonds with a break limit are drawn
/// from red (the weakest of their group) to blue (the strongest), on a log
/// scale; a bond broken at the current frame is hidden (dark grey while
/// selected, #865). A
/// group whose bonds are all equally strong keeps the usual colour.
/// Worked out once per drawing, for every constraint at once.
pub(crate) struct BondShades {
    broken: std::collections::HashSet<u64>,
    /// Per parent item, the log of the weakest and strongest Break Force.
    range: std::collections::HashMap<Option<u64>, (f64, f64)>,
}

/// The weakest and strongest bond's colours, and a broken bond's.
const WEAK_BOND: [u8; 3] = [235, 80, 60];
const STRONG_BOND: [u8; 3] = [70, 140, 245];
const BROKEN_BOND: egui::Color32 = egui::Color32::from_rgb(70, 70, 70);

impl BondShades {
    pub(crate) fn new(editor: &operandi_core::Editor) -> Self {
        let mut range = std::collections::HashMap::<Option<u64>, (f64, f64)>::new();
        for item in editor.scene.physics_constraints() {
            if let Some(f) = item.physics_constraint().and_then(|c| c.break_force)
                && f > 0.0
            {
                let r = range.entry(item.parent).or_insert((f.ln(), f.ln()));
                *r = (r.0.min(f.ln()), r.1.max(f.ln()));
            }
        }
        Self {
            broken: editor.physics_broken_constraints().into_iter().collect(),
            range,
        }
    }

    /// Whether constraint `id` is broken at the current frame: then it
    /// isn't drawn unless selected (#865).
    pub(crate) fn is_broken(&self, id: u64) -> bool {
        self.broken.contains(&id)
    }

    /// Constraint `item`'s colour in the bond view, or `None` for the
    /// usual one.
    pub(crate) fn color(&self, item: &operandi_core::Item) -> Option<egui::Color32> {
        if self.broken.contains(&item.id) {
            return Some(BROKEN_BOND);
        }
        let f = item
            .physics_constraint()?
            .break_force
            .filter(|&f| f > 0.0)?;
        let &(lo, hi) = self.range.get(&item.parent)?;
        if hi - lo < 1e-9 {
            return None;
        }
        let t = ((f.ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
        let mix = |k: usize| {
            (f64::from(WEAK_BOND[k]) + (f64::from(STRONG_BOND[k]) - f64::from(WEAK_BOND[k])) * t)
                .round() as u8
        };
        Some(egui::Color32::from_rgb(mix(0), mix(1), mix(2)))
    }
}
