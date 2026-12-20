//! Physics forces in the app (physics stage 3, app side): the Dynamics
//! Force tab, the force commands' answers (UIC-03), the Goal rows of a
//! body's Physics tab, and the force's viewport drawing: an arrow along
//! its Y axis (rings for vortex and radial forces) and its falloff's
//! outline.
//!
//! Every edit goes through `Command::Physics` (`PhysicsCommand::Force` or
//! `EditBody`), the same operations `operandi.physics.force.set` and
//! `operandi.physics.set` run (UIC-225). Labels and defaults are
//! provisional (PHYS-Q12).
use crate::unavailable::Gate;
use crate::*;
use operandi_core::physics_commands::PhysicsCommand;
use operandi_core::physics_force_commands::ForceCommand;
use operandi_core::physics_forces::{
    FalloffCurve, FalloffKind, ForceEdit, ForceType, MAX_OCTAVES, PhysicsForce,
};
use operandi_core::physics_items::{BodyRole, PhysicsBody};

use crate::camera_light_ui::{Mark, ring};

/// The Properties tab of a Dynamics Force item.
pub(crate) const FORCE_TAB: &str = "Dynamics Force";

const FALLOFF_OFF: &str = "Pick a Falloff shape first";
const GOAL_OFF: &str = "Pick a Goal item first";
const DYNAMIC_ONLY: &str = "Only dynamic bodies follow a goal";
/// Segments of a drawn ring.
const RING_SEGMENTS: usize = 32;

/// The force commands' answers (UIC-03): greyed, with the reason, in a
/// build without physics. A force can be added with nothing selected.
pub(crate) fn force_answers(r: &mut crate::command_handlers::Commands) {
    use operandi_core::command_runtime::CommandState;
    fn state() -> CommandState {
        CommandState {
            unavailable: (!cfg!(feature = "physics"))
                .then(|| "This build of Operandi has no physics".to_owned()),
            on: false,
            title: None,
        }
    }
    for name in ["operandi.physics.events", "operandi.physics.force.add"] {
        r.answer(name, |_, _| state())
            .unwrap_or_else(|e| panic!("{e}"));
    }
}

impl Operandi {
    /// The key light (UIC-112) of the next physics row, for the channels
    /// `names` of the selected items; `changed`: not a new item's value.
    pub(crate) fn physics_row_light(&self, names: &[&str], changed: bool) {
        let names: Vec<String> = names.iter().map(|n| (*n).to_owned()).collect();
        self.anim_row_names(&names, changed);
    }

    /// The Dynamics Force tab (UIC-100..124 rows).
    pub(crate) fn physics_force_tab(&mut self, ui: &mut Ui) {
        let Some(item) = self.editor.scene.active().cloned() else {
            return;
        };
        let Some(old) = item.physics_force().cloned() else {
            return;
        };
        let bodies: Vec<(u64, String)> = self
            .editor
            .scene
            .items
            .iter()
            .filter(|i| {
                i.physics_body()
                    .is_some_and(|b| b.role == BodyRole::Dynamic)
            })
            .map(|i| (i.id, i.name.clone()))
            .collect();
        let mut next = old.clone();
        // UIC-112: each row is a channel (physics_channels.rs).
        let light = |names: &[&str], changed: bool| self.physics_row_light(names, changed);
        crate::form::rows::section(ui, "Force", false, |ui| {
            force_rows(ui, item.id, &mut next, &light);
        });
        crate::form::rows::section(ui, "Falloff", false, |ui| {
            falloff_rows(ui, item.id, &mut next, &light);
        });
        crate::form::rows::section(ui, "Bodies", false, |ui| {
            body_rows(ui, &mut next, &bodies);
        });
        if let Some(edit) = force_change(&old, &next) {
            self.run(Command::Physics(PhysicsCommand::Force(
                ForceCommand::Edit {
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
                    ui.colored_label(theme::error(), problem);
                }
            }
        }
    }

    /// A Dynamics Force's viewport lines: an arrow along its Y axis (two
    /// for radial and Newton forces, a ring for a vortex) a constant size
    /// on screen, and its falloff's outline in the item's space.
    pub(crate) fn physics_force_marks(
        &self,
        item: &operandi_core::Item,
        r: Rect,
        grow: f64,
    ) -> Option<Vec<Mark>> {
        let f = item.physics_force()?;
        let world = self.editor.scene.world_matrix(item.id).ok()?;
        let at = world.transform_point3(DVec3::ZERO);
        let mpp = self.camera.metres_per_pixel(at, r)?;
        let half =
            mpp * operandi_core::camera_light_defaults::GROUP_LOCATOR_GLYPH_POINTS * 0.5 * grow;
        let (_, turn, _) = world.to_scale_rotation_translation();
        // The glyph keeps its size on screen; the falloff scales with the item.
        let glyph = glam::DMat4::from_rotation_translation(turn, at);
        let mut marks = force_glyph(glyph, f, half);
        if f.enabled {
            marks.extend(falloff_marks(world, f));
        }
        Some(marks)
    }
}

/// The glyph of one force in `frame`'s space, `half` metres across.
fn force_glyph(frame: glam::DMat4, f: &PhysicsForce, half: f64) -> Vec<Mark> {
    let p = |v: DVec3| frame.transform_point3(v * half);
    let mut marks = Vec::new();
    let arrow = |from: DVec3, to: DVec3, marks: &mut Vec<Mark>| {
        marks.push(Mark::Line([p(from), p(to)]));
        let dir = (to - from).normalize_or_zero();
        let side = if dir.abs().dot(DVec3::X) > 0.9 {
            DVec3::Z
        } else {
            DVec3::X
        };
        let back = to - dir * 0.35;
        marks.push(Mark::Fill(vec![
            p(to),
            p(back + side * 0.15),
            p(back - side * 0.15),
        ]));
    };
    match f.kind {
        ForceType::Radial | ForceType::Newton => {
            // Out for a radial push, in for a pull (Newton, or a negative
            // radial strength).
            let outward = f.kind == ForceType::Radial && f.strength >= 0.0;
            for dir in [
                DVec3::X,
                -DVec3::X,
                DVec3::Y,
                -DVec3::Y,
                DVec3::Z,
                -DVec3::Z,
            ] {
                let (a, b) = if outward {
                    (dir * 0.25, dir)
                } else {
                    (dir, dir * 0.25)
                };
                arrow(a, b, &mut marks);
            }
        }
        ForceType::Vortex => {
            // A ring around Y with an arrow showing which way it turns.
            let flat = frame
                * glam::DMat4::from_scale(DVec3::splat(half))
                * glam::DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2);
            marks.extend(ring(flat, 0.8, 0.8, 0.0, RING_SEGMENTS, false));
            let turn = if f.strength >= 0.0 { 1.0 } else { -1.0 };
            arrow(
                DVec3::new(0.8, 0.0, 0.3 * turn),
                DVec3::new(0.8, 0.0, -0.3 * turn),
                &mut marks,
            );
            marks.push(Mark::Axis([p(-DVec3::Y), p(DVec3::Y)], 1));
        }
        ForceType::Drag => {
            // Short arrows against an imagined motion along Y.
            for x in [-0.4, 0.0, 0.4] {
                arrow(
                    DVec3::new(x, 0.5, 0.0),
                    DVec3::new(x, -0.3, 0.0),
                    &mut marks,
                );
            }
        }
        ForceType::Turbulence => {
            // A wavy line along Y.
            let n = 16;
            let wave = |k: usize| {
                let t = k as f64 / n as f64;
                DVec3::new(
                    (t * std::f64::consts::TAU * 2.0).sin() * 0.25,
                    t * 2.0 - 1.0,
                    0.0,
                )
            };
            for k in 0..n {
                marks.push(Mark::Line([p(wave(k)), p(wave(k + 1))]));
            }
            arrow(
                wave(n) - DVec3::Y * 0.3,
                wave(n) + DVec3::Y * 0.2,
                &mut marks,
            );
        }
        ForceType::Directional | ForceType::Wind => {
            let sign = if f.strength >= 0.0 { 1.0 } else { -1.0 };
            arrow(-DVec3::Y * sign, DVec3::Y * sign, &mut marks);
            if f.kind == ForceType::Wind {
                for x in [-0.4, 0.4] {
                    marks.push(Mark::Dotted([
                        p(DVec3::new(x, -0.6 * sign, 0.0)),
                        p(DVec3::new(x, 0.6 * sign, 0.0)),
                    ]));
                }
            }
        }
    }
    marks
}

/// The falloff's outline, dotted, in the item's own (scaled) space.
fn falloff_marks(world: glam::DMat4, f: &PhysicsForce) -> Vec<Mark> {
    let [x, y, z] = f.falloff_size;
    let flat = |m: glam::DMat4| m * glam::DMat4::from_rotation_x(std::f64::consts::FRAC_PI_2);
    let n = RING_SEGMENTS;
    match f.falloff {
        FalloffKind::None => Vec::new(),
        FalloffKind::Sphere => {
            let mut marks = ring(world, x, x, 0.0, n, true);
            marks.extend(ring(flat(world), x, x, 0.0, n, true));
            let side = world * glam::DMat4::from_rotation_y(std::f64::consts::FRAC_PI_2);
            marks.extend(ring(side, x, x, 0.0, n, true));
            marks
        }
        FalloffKind::Cylinder => {
            // Rings at both ends of the Y extent and four side lines.
            let mut marks = ring(flat(world), x, x, y, n, true);
            marks.extend(ring(flat(world), x, x, -y, n, true));
            for (a, b) in [(x, 0.0), (-x, 0.0), (0.0, x), (0.0, -x)] {
                marks.push(Mark::Dotted([
                    world.transform_point3(DVec3::new(a, -y, b)),
                    world.transform_point3(DVec3::new(a, y, b)),
                ]));
            }
            marks
        }
        FalloffKind::Box => {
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
        FalloffKind::Linear => vec![
            Mark::Dotted([
                world.transform_point3(DVec3::ZERO),
                world.transform_point3(DVec3::Y * y),
            ]),
            Mark::Dot(world.transform_point3(DVec3::Y * y)),
        ],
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

/// Gives the next row the key light of the channels named, and whether it
/// differs from a new item's.
pub(crate) type RowLights<'a> = &'a dyn Fn(&[&str], bool);

/// Enable, Type, Strength, Ignore Mass and the type's own settings.
fn force_rows(ui: &mut Ui, id: u64, next: &mut PhysicsForce, light: RowLights) {
    use operandi_core::physics_forces::{SPEED_LIMIT, STRENGTH_LIMIT};
    let new = PhysicsForce::default();
    light(&["forceEnable"], next.enabled != new.enabled);
    crate::option_row::check(ui, "Enable", &mut next.enabled)
        .on_hover_text("Off leaves the force in the scene without pushing anything");
    let kinds: Vec<(ForceType, &str)> =
        ForceType::ALL.into_iter().map(|k| (k, k.label())).collect();
    light(&["forceType"], next.kind != new.kind);
    crate::option_row::choice(
        ui,
        &format!("force-type-{id}"),
        "Type",
        &mut next.kind,
        &kinds,
    )
    .response
    .on_hover_text(
        "Directional pushes along Y; Wind pulls bodies to its speed; Radial pushes out; \
             Newton pulls in; Drag slows; Vortex turns around Y; Turbulence pushes at random",
    );
    let unit = format!(" {}", next.kind.strength_unit(next.per_mass));
    light(&["forceStrength"], next.strength != new.strength);
    number(
        ui,
        "Strength",
        &mut next.strength,
        0.1,
        (-STRENGTH_LIMIT, STRENGTH_LIMIT),
        &unit,
    );
    light(&["forceIgnoreMass"], next.per_mass != new.per_mass);
    crate::option_row::check(ui, "Ignore Mass", &mut next.per_mass)
        .on_hover_text("Push light and heavy bodies the same (an acceleration, not a force)");
    match next.kind {
        ForceType::Wind => {
            light(&["forceSpeed"], next.speed != new.speed);
            number(
                ui,
                "Speed",
                &mut next.speed,
                0.1,
                (0.0, SPEED_LIMIT),
                " m/s",
            );
        }
        ForceType::Newton => {
            light(&["forceSoftening"], next.softening != new.softening);
            crate::option_row::field_row(ui, "Softening", |ui| {
                ui.add(
                    crate::numeric_tab::DragValue::new(&mut next.softening)
                        .speed(0.01)
                        .range(0.0..=1.0e4)
                        .distance(),
                )
                .on_hover_text("Keeps the pull finite near the centre");
            });
        }
        ForceType::Drag => {
            light(&["forceSpinDrag"], next.spin_drag != new.spin_drag);
            number(
                ui,
                "Spin Drag",
                &mut next.spin_drag,
                0.05,
                (0.0, 1.0e4),
                " 1/s",
            );
        }
        ForceType::Vortex => {
            light(&["forceInward"], next.inward != new.inward);
            number(ui, "Inward", &mut next.inward, 0.01, (0.0, 1.0), "");
        }
        ForceType::Turbulence => {
            light(&["forceFrequency"], next.frequency != new.frequency);
            number(
                ui,
                "Frequency",
                &mut next.frequency,
                0.01,
                (1.0e-4, 1.0e3),
                " 1/m",
            );
            let mut octaves = f64::from(next.octaves);
            light(&["forceOctaves"], next.octaves != new.octaves);
            number(
                ui,
                "Octaves",
                &mut octaves,
                0.05,
                (1.0, f64::from(MAX_OCTAVES)),
                "",
            );
            next.octaves = octaves.round() as u32;
            let mut seed = f64::from(next.seed);
            light(&["forceSeed"], next.seed != new.seed);
            number(ui, "Seed", &mut seed, 1.0, (0.0, f64::from(u32::MAX)), "");
            next.seed = seed.round() as u32;
            light(&["forceSpeed"], next.speed != new.speed);
            number(
                ui,
                "Drift Speed",
                &mut next.speed,
                0.05,
                (0.0, SPEED_LIMIT),
                " m/s",
            );
        }
        ForceType::Directional | ForceType::Radial => {}
    }
}

/// Falloff, Size, Curve, Invert.
fn falloff_rows(ui: &mut Ui, id: u64, next: &mut PhysicsForce, light: RowLights) {
    let new = PhysicsForce::default();
    let kinds: Vec<(FalloffKind, &str)> = FalloffKind::ALL
        .into_iter()
        .map(|k| (k, k.label()))
        .collect();
    light(&["forceFalloff"], next.falloff != new.falloff);
    crate::option_row::choice(
        ui,
        &format!("force-falloff-{id}"),
        "Falloff",
        &mut next.falloff,
        &kinds,
    )
    .response
    .on_hover_text("Where the force reaches; None reaches everywhere");
    ui.gated_ui(
        (next.falloff == FalloffKind::None).then_some(FALLOFF_OFF),
        |ui| {
            let mut size = next.falloff_size;
            light(
                &[
                    "forceFalloffSizeX",
                    "forceFalloffSizeY",
                    "forceFalloffSizeZ",
                ],
                size != new.falloff_size,
            );
            crate::option_row::vector(
                ui,
                "Size",
                &["X", "Y", "Z"],
                "Radius in X, half height or length in Y, box half sizes in X, Y and Z \
                 (scaled with the item)",
                |ui, k| {
                    ui.add(
                        crate::numeric_tab::DragValue::new(&mut size[k])
                            .speed(0.01)
                            .range(0.0..=operandi_core::physics_forces::SIZE_LIMIT)
                            .distance(),
                    );
                },
            );
            next.falloff_size = size;
            let curves: Vec<(FalloffCurve, &str)> = FalloffCurve::ALL
                .into_iter()
                .map(|c| (c, c.label()))
                .collect();
            light(&["forceCurve"], next.curve != new.curve);
            crate::option_row::choice(
                ui,
                &format!("force-curve-{id}"),
                "Curve",
                &mut next.curve,
                &curves,
            )
            .response
            .on_hover_text("How the force fades from full inside to nothing at the edge");
            light(&["forceInvert"], next.invert != new.invert);
            crate::option_row::check(ui, "Invert", &mut next.invert)
                .on_hover_text("Push outside the shape instead of inside");
        },
    );
}

/// All Bodies, then one switch per dynamic body.
fn body_rows(ui: &mut Ui, next: &mut PhysicsForce, bodies: &[(u64, String)]) {
    let mut all = next.bodies.is_empty();
    crate::option_row::check(ui, "All Dynamic Bodies", &mut all)
        .on_hover_text("Push every dynamic body, or only the ones switched on below");
    if all {
        next.bodies.clear();
        return;
    }
    if next.bodies.is_empty()
        && let Some((first, _)) = bodies.first()
    {
        // Turning All off starts from the first body, so the force still
        // pushes something.
        next.bodies.push(*first);
    }
    for (id, name) in bodies {
        let mut on = next.bodies.contains(id);
        let was = on;
        crate::option_row::check(ui, name, &mut on);
        if on != was {
            if on {
                next.bodies.push(*id);
                next.bodies.sort_unstable();
            } else {
                next.bodies.retain(|b| b != id);
            }
        }
    }
}

/// The Goal rows of a body's Physics tab: Goal, Goal Strength, Goal
/// Damping, Goal Turns.
pub(crate) fn goal_rows(
    ui: &mut Ui,
    id: u64,
    next: &mut PhysicsBody,
    items: &[(Option<u64>, String)],
    light: RowLights,
) {
    let new = PhysicsBody::default();
    ui.gated_ui(
        (next.role != BodyRole::Dynamic).then_some(DYNAMIC_ONLY),
        |ui| {
            let choices: Vec<(Option<u64>, &str)> = std::iter::once((None, "None"))
                .chain(
                    items
                        .iter()
                        .filter(|(i, _)| *i != Some(id))
                        .map(|(i, n)| (*i, n.as_str())),
                )
                .collect();
            crate::option_row::choice(
                ui,
                &format!("physics-goal-{id}"),
                "Goal",
                &mut next.goal,
                &choices,
            )
            .response
            .on_hover_text("An item whose (animated) place pulls this body, like a spring");
            ui.gated_ui(next.goal.is_none().then_some(GOAL_OFF), |ui| {
                let range = operandi_core::physics_items::GOAL_RANGE;
                light(
                    &["bodyGoalStrength"],
                    next.goal_stiffness != new.goal_stiffness,
                );
                number(
                    ui,
                    "Goal Strength",
                    &mut next.goal_stiffness,
                    1.0,
                    (*range.start(), *range.end()),
                    " 1/s²",
                );
                light(&["bodyGoalDamping"], next.goal_damping != new.goal_damping);
                number(
                    ui,
                    "Goal Damping",
                    &mut next.goal_damping,
                    0.5,
                    (*range.start(), *range.end()),
                    " 1/s",
                );
                light(&["bodyGoalTurns"], next.goal_turn != new.goal_turn);
                crate::option_row::check(ui, "Goal Turns", &mut next.goal_turn)
                    .on_hover_text("The goal turns the body to its own rotation too");
            });
        },
    );
}

/// The one setting the panel changed this frame, as an edit.
fn force_change(old: &PhysicsForce, new: &PhysicsForce) -> Option<ForceEdit> {
    let edits = [
        (old.enabled != new.enabled).then_some(ForceEdit::Enabled(new.enabled)),
        (old.kind != new.kind).then_some(ForceEdit::Kind(new.kind)),
        (old.strength != new.strength).then_some(ForceEdit::Strength(new.strength)),
        (old.per_mass != new.per_mass).then_some(ForceEdit::PerMass(new.per_mass)),
        (old.speed != new.speed).then_some(ForceEdit::Speed(new.speed)),
        (old.softening != new.softening).then_some(ForceEdit::Softening(new.softening)),
        (old.spin_drag != new.spin_drag).then_some(ForceEdit::SpinDrag(new.spin_drag)),
        (old.inward != new.inward).then_some(ForceEdit::Inward(new.inward)),
        (old.frequency != new.frequency).then_some(ForceEdit::Frequency(new.frequency)),
        (old.octaves != new.octaves).then_some(ForceEdit::Octaves(new.octaves)),
        (old.seed != new.seed).then_some(ForceEdit::Seed(new.seed)),
        (old.falloff != new.falloff).then_some(ForceEdit::Falloff(new.falloff)),
        (old.falloff_size != new.falloff_size).then_some(ForceEdit::FalloffSize(new.falloff_size)),
        (old.curve != new.curve).then_some(ForceEdit::Curve(new.curve)),
        (old.invert != new.invert).then_some(ForceEdit::Invert(new.invert)),
        (old.bodies != new.bodies).then_some(ForceEdit::Bodies(new.bodies.clone())),
    ];
    edits.into_iter().flatten().next()
}
