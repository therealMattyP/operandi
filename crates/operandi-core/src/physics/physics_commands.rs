//! The physics commands (physics handoff spec, stage 0 and 1, core side):
//! Make Dynamic, Make Kinematic, Make Collider, removing a body, editing a
//! body or a solver, adding a solver, simulating, clearing the cache and
//! baking. Buttons, menus, the command line, scripts and the MCP bridge
//! all run them through `operandi.physics.*` lines.
//!
//! The names are Operandi's own (the reference name map has none) and
//! provisional placeholders (docs/COMMAND_NAMES.md, NAMES-NEEDED.md).
use glam::DVec3;
use serde_json::{Map, Value, json};

use crate::physics_items::{
    BodyEdit, BodyRole, ColliderChoice, MassMode, PhysicsBody, PhysicsData, SolverEdit,
    SolverMethod, solver_range,
};
use crate::{Command, Editor, Result, Scene};

type Args = Map<String, Value>;

/// An undoable physics edit (`Command::Physics`).
#[derive(Clone, Debug, PartialEq)]
pub enum PhysicsCommand {
    /// Gives `items` a body of `role`, keeping the settings of those that
    /// have one; adds a Dynamics Solver when the scene has none.
    Make {
        items: Vec<u64>,
        role: BodyRole,
    },
    /// Takes the body block off `items`.
    Remove {
        items: Vec<u64>,
    },
    EditBody {
        items: Vec<u64>,
        edit: BodyEdit,
    },
    AddSolver,
    EditSolver {
        item: u64,
        edit: SolverEdit,
    },
    /// Bakes the simulated motion of `items` (all dynamic bodies when
    /// empty) into transform keys, one undo step (physics_bake.rs).
    Bake {
        items: Vec<u64>,
    },
    /// Adds, edits or glues constraints (physics_constraint_commands.rs).
    Constraint(crate::physics_constraint_commands::ConstraintCommand),
    /// Adds or edits forces (physics_force_commands.rs).
    Force(crate::physics_force_commands::ForceCommand),
    /// Adds or edits particle systems and emitters, or puts a Replicator
    /// on particles (physics_particle_commands.rs).
    Particles(crate::physics_particle_commands::ParticleCommand),
    /// Writes simulated Instancer copies into their Point Sources and
    /// ends the Instancers' physics (physics_replicas.rs).
    FreezeReplicas {
        items: Vec<u64>,
    },
    /// Makes, edits, pins or freezes cloth (physics_cloth_commands.rs).
    Cloth(crate::physics_cloth_commands::ClothCommand),
    /// Makes or edits sand, snow, soil and liquids
    /// (physics_continua_commands.rs).
    Continuum(crate::physics_continua_commands::ContinuumCommand),
    /// Adds Smoke Domains, makes or edits smoke and fire sources
    /// (physics_smoke_commands.rs).
    Smoke(crate::physics_smoke_commands::SmokeCommand),
    /// Adds, edits or freezes Particle Surfaces
    /// (physics_surface_commands.rs).
    Surface(crate::physics::physics_surface_commands::SurfaceCommand),
    /// Adds or edits Whitewater items (physics_whitewater_commands.rs).
    Whitewater(crate::physics::physics_whitewater_commands::WhitewaterCommand),
    /// Adds or edits World items (physics_world_commands.rs).
    World(crate::physics::physics_world_commands::WorldCommand),
    /// Breaks a mesh into glued pieces (physics_shatter.rs).
    Shatter {
        item: u64,
        options: crate::physics_shatter::ShatterOptions,
    },
}

const NOT_A_BODY: &str = "Select meshes or locators that are physics bodies";
const NOTHING_TO_MAKE: &str = "Select the meshes or locators to make physics bodies";

impl Editor {
    pub(crate) fn physics(&mut self, cmd: PhysicsCommand) -> Result<()> {
        self.require_idle()?;
        match cmd {
            PhysicsCommand::Make { items, role } => self.physics_make(&items, role),
            PhysicsCommand::Remove { items } => {
                let items = bodies_among(&self.scene, &items)?;
                self.physics_edit_items("Remove Physics", &items, |item| {
                    if item.physics_body().is_some() {
                        item.common.physics = None;
                    }
                })
            }
            PhysicsCommand::EditBody { items, edit } => {
                edit.check()?;
                if let BodyEdit::Solver(Some(id)) = edit
                    && self
                        .scene
                        .item(id)
                        .and_then(|i| i.dynamics_solver())
                        .is_none()
                {
                    return Err("That item isn't a Dynamics Solver".into());
                }
                if let BodyEdit::Link(Some(id)) = edit
                    && self
                        .scene
                        .item(id)
                        .and_then(|i| i.physics_constraint())
                        .is_none()
                {
                    return Err("Link copies with a Dynamics Constraint item".into());
                }
                let items = bodies_among(&self.scene, &items)?;
                if let BodyEdit::Role(BodyRole::Dynamic) = edit {
                    self.refuse_dynamic_meshes(&items)?;
                }
                if let BodyEdit::Shape(ColliderChoice::Mesh) = edit {
                    self.refuse_moving_meshes(&items)?;
                }
                self.physics_edit_items(edit.label(), &items, |item| {
                    if let Some(body) = item.physics_body_mut() {
                        edit.apply(body);
                    }
                })
            }
            PhysicsCommand::AddSolver => {
                let before = self.scene.clone();
                let id = self.scene.add_dynamics_solver()?;
                self.scene.select_item(Some(id));
                self.record("Add Dynamics Solver".into(), before);
                Ok(())
            }
            PhysicsCommand::EditSolver { item, edit } => {
                edit.check()?;
                if self
                    .scene
                    .item(item)
                    .and_then(|i| i.dynamics_solver())
                    .is_none()
                {
                    return Err("That item isn't a Dynamics Solver".into());
                }
                let before = self.scene.clone();
                let solver = self.scene.item_mut(item).expect("checked");
                let settings = solver.dynamics_solver_mut().expect("checked");
                edit.apply(settings);
                if let (Some(start), Some(end)) = (settings.start, settings.end)
                    && start > end
                {
                    self.scene = before;
                    return Err("The solver's start frame is after its end frame".into());
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
            PhysicsCommand::Bake { items } => self.physics_bake(&items),
            PhysicsCommand::Constraint(c) => self.physics_constraint(c),
            PhysicsCommand::Force(c) => self.physics_force(c),
            PhysicsCommand::Particles(c) => self.physics_particles(c),
            PhysicsCommand::FreezeReplicas { items } => self.physics_freeze_replicas(&items),
            PhysicsCommand::Cloth(c) => self.physics_cloth(c),
            PhysicsCommand::Continuum(c) => self.physics_continuum(c),
            PhysicsCommand::Smoke(c) => self.physics_smoke(c),
            PhysicsCommand::Surface(c) => self.physics_surface(c),
            PhysicsCommand::Whitewater(c) => self.physics_whitewater(c),
            PhysicsCommand::World(c) => self.physics_world(c),
            PhysicsCommand::Shatter { item, options } => self.physics_shatter(item, options),
        }
    }

    fn physics_make(&mut self, items: &[u64], role: BodyRole) -> Result<()> {
        let items: Vec<u64> = items
            .iter()
            .copied()
            .filter(|&id| self.scene.item(id).is_some_and(|i| i.can_be_body()))
            .collect();
        if items.is_empty() {
            return Err(NOTHING_TO_MAKE.into());
        }
        if role == BodyRole::Dynamic {
            self.refuse_dynamic_meshes(&items)?;
        }
        let before = self.scene.clone();
        if self.scene.dynamics_solvers().next().is_none() {
            self.scene.add_dynamics_solver()?;
        }
        for &id in &items {
            let item = self.scene.item_mut(id).expect("checked");
            if item.physics_body().is_none() {
                item.common.physics = Some(Box::new(PhysicsData::Body(PhysicsBody::default())));
            }
            if let Some(body) = item.physics_body_mut() {
                body.role = role;
            }
        }
        self.record(role.make_label().into(), before);
        Ok(())
    }

    /// A mesh collider (`ColliderChoice::Mesh`) can't move with the solver.
    fn refuse_dynamic_meshes(&self, items: &[u64]) -> Result<()> {
        let mesh_shaped = items.iter().any(|&id| {
            self.scene
                .item(id)
                .and_then(|i| i.physics_body())
                .is_some_and(|b| b.shape == ColliderChoice::Mesh)
        });
        if mesh_shaped {
            return Err("A dynamic body needs a convex shape: set its Collision Shape to Automatic, Convex Hull or Convex Decomposition first".into());
        }
        Ok(())
    }

    fn refuse_moving_meshes(&self, items: &[u64]) -> Result<()> {
        let dynamic = items.iter().any(|&id| {
            self.scene
                .item(id)
                .and_then(|i| i.physics_body())
                .is_some_and(|b| b.role == BodyRole::Dynamic)
        });
        if dynamic {
            return Err("The Mesh shape is only for kinematic bodies and colliders; use Convex Decomposition for a concave dynamic body".into());
        }
        Ok(())
    }

    fn physics_edit_items(
        &mut self,
        label: &str,
        items: &[u64],
        edit: impl Fn(&mut crate::Item),
    ) -> Result<()> {
        let before = self.scene.clone();
        for &id in items {
            if let Some(item) = self.scene.item_mut(id) {
                edit(item);
            }
        }
        self.record(label.into(), before);
        Ok(())
    }
}

/// The items of `items` that carry a body; refuses when none does.
fn bodies_among(scene: &Scene, items: &[u64]) -> Result<Vec<u64>> {
    let bodies: Vec<u64> = items
        .iter()
        .copied()
        .filter(|&id| scene.item(id).and_then(|i| i.physics_body()).is_some())
        .collect();
    if bodies.is_empty() {
        return Err(NOT_A_BODY.into());
    }
    Ok(bodies)
}

/// The `item` argument, or the picked items.
fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

/// A whole number argument (a number or its text); `None` when not given.
pub(crate) fn whole_arg(a: &Args, name: &str) -> Result<Option<i64>> {
    match a.get(name) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(n)) => n
            .as_i64()
            .map(Some)
            .ok_or_else(|| format!("{name} is a whole number")),
        Some(Value::String(s)) => s
            .trim()
            .parse()
            .map(Some)
            .map_err(|_| format!("{name} is a whole number")),
        Some(_) => Err(format!("{name} is a whole number")),
    }
}

/// An item id argument; `None` when not given.
pub(crate) fn id_arg(a: &Args, name: &str) -> Result<Option<u64>> {
    whole_arg(a, name)?
        .map(|id| u64::try_from(id).map_err(|_| format!("{name} is an item id")))
        .transpose()
}

/// The solver `item` names, or the selected one, or the scene's first.
pub(crate) fn solver_arg(e: &Editor, a: &Args) -> Result<u64> {
    if let Some(id) = id_arg(a, "item")? {
        return Ok(id);
    }
    let selected = e
        .scene
        .selection
        .item
        .filter(|&id| e.scene.item(id).is_some_and(|i| i.is_dynamics_solver()));
    selected
        .or_else(|| e.scene.dynamics_solvers().next().map(|s| s.id))
        .ok_or_else(|| "The scene has no Dynamics Solver".into())
}

pub(crate) fn number(a: &Args) -> Result<f64> {
    match a.get("value") {
        Some(Value::Number(n)) => n.as_f64().ok_or_else(|| "value is a number".into()),
        Some(Value::String(s)) => s.trim().parse().map_err(|_| "value is a number".into()),
        _ => Err("value is a number".into()),
    }
}

pub(crate) fn boolean(a: &Args) -> Result<bool> {
    match a.get("value") {
        Some(Value::Bool(b)) => Ok(*b),
        Some(Value::Number(n)) => Ok(n.as_f64().unwrap_or(0.0) != 0.0),
        Some(Value::String(s)) => match s.trim().to_ascii_lowercase().as_str() {
            "true" | "on" | "1" | "yes" => Ok(true),
            "false" | "off" | "0" | "no" => Ok(false),
            _ => Err("value is on or off".into()),
        },
        _ => Err("value is on or off".into()),
    }
}

pub(crate) fn vector(a: &Args) -> Result<DVec3> {
    let bad = || "value is [x, y, z]".to_string();
    let list: Vec<f64> = match a.get("value") {
        Some(Value::Array(v)) => v
            .iter()
            .map(|x| x.as_f64().ok_or_else(bad))
            .collect::<Result<_>>()?,
        Some(Value::String(s)) => s
            .trim_matches(|c| c == '[' || c == ']' || c == '(' || c == ')')
            .split([',', ' '])
            .filter(|p| !p.is_empty())
            .map(|p| p.trim().parse().map_err(|_| bad()))
            .collect::<Result<_>>()?,
        _ => return Err(bad()),
    };
    match list[..] {
        [x, y, z] => Ok(DVec3::new(x, y, z)),
        _ => Err(bad()),
    }
}

pub(crate) fn text(a: &Args) -> Result<String> {
    match a.get("value") {
        Some(Value::String(s)) => Ok(s.trim().to_string()),
        Some(v) => Ok(v.to_string()),
        None => Err("value is missing".into()),
    }
}

fn whole<T: TryFrom<i64>>(a: &Args) -> Result<T> {
    let v = number(a)?;
    if v.fract() != 0.0 {
        return Err("value is a whole number".into());
    }
    T::try_from(v as i64).map_err(|_| "value is out of range".into())
}

/// `operandi.physics.set attr:<name> value:<v>`'s edit.
fn body_edit(a: &Args) -> Result<BodyEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    Ok(match attr {
        "role" | "type" => BodyEdit::Role(
            BodyRole::from_word(&text(a)?).ok_or("type is dynamic, kinematic or collider")?,
        ),
        "shape" => BodyEdit::Shape(
            ColliderChoice::from_word(&text(a)?)
                .ok_or("shape is auto, box, sphere, capsule, convexHull, mesh or decomposition")?,
        ),
        "massMode" => BodyEdit::MassMode(match text(a)?.to_ascii_lowercase().as_str() {
            "density" => MassMode::Density,
            "mass" => MassMode::Mass,
            _ => return Err("massMode is density or mass".into()),
        }),
        "density" => BodyEdit::Density(number(a)?),
        "mass" => BodyEdit::Mass(number(a)?),
        "friction" => BodyEdit::Friction(number(a)?),
        "bounce" => BodyEdit::Restitution(number(a)?),
        "margin" => BodyEdit::Margin(number(a)?),
        "velocity" => BodyEdit::Velocity(vector(a)?),
        "spin" => BodyEdit::Spin(vector(a)?),
        "sleep" => BodyEdit::MaySleep(boolean(a)?),
        "asleep" => BodyEdit::StartAsleep(boolean(a)?),
        "reshape" => BodyEdit::Reshape(boolean(a)?),
        "group" => BodyEdit::Group(whole(a)?),
        "filter" => BodyEdit::Filter(whole(a)?),
        "size" => BodyEdit::Size(number(a)?),
        "solver" => BodyEdit::Solver(match whole::<u64>(a)? {
            0 => None,
            id => Some(id),
        }),
        "goal" => BodyEdit::Goal(
            if text(a).is_ok_and(|t| ["none", "off", ""].contains(&t.to_ascii_lowercase().as_str()))
            {
                None
            } else {
                match whole::<u64>(a)? {
                    0 => None,
                    id => Some(id),
                }
            },
        ),
        "goalStrength" => BodyEdit::GoalStiffness(number(a)?),
        "goalDamping" => BodyEdit::GoalDamping(number(a)?),
        "linearDamping" => BodyEdit::LinearDamping(number(a)?),
        "angularDamping" => BodyEdit::AngularDamping(number(a)?),
        "gravityScale" => BodyEdit::GravityScale(number(a)?),
        "goalTurn" => BodyEdit::GoalTurn(boolean(a)?),
        "link" => BodyEdit::Link(
            if text(a).is_ok_and(|t| ["none", "off", ""].contains(&t.to_ascii_lowercase().as_str()))
            {
                None
            } else {
                match whole::<u64>(a)? {
                    0 => None,
                    id => Some(id),
                }
            },
        ),
        "linkClosed" => BodyEdit::LinkClosed(boolean(a)?),
        "temperature" => BodyEdit::Temperature(number(a)?),
        other => return Err(format!("Unknown body setting {other}")),
    })
}

/// `operandi.physics.solver.set attr:<name> value:<v>`'s edit. A frame of
/// `auto` follows the scene's time range again.
fn solver_edit(a: &Args) -> Result<SolverEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    let frame = |a: &Args| -> Result<Option<i64>> {
        if text(a).is_ok_and(|t| t.eq_ignore_ascii_case("auto")) {
            return Ok(None);
        }
        whole(a).map(Some)
    };
    Ok(match attr {
        "enable" => SolverEdit::Enabled(boolean(a)?),
        "start" => SolverEdit::Start(frame(a)?),
        "end" => SolverEdit::End(frame(a)?),
        "substeps" => SolverEdit::Substeps(whole(a)?),
        "iterations" => SolverEdit::Iterations(whole(a)?),
        "gravity" => SolverEdit::Gravity(vector(a)?),
        "seed" => SolverEdit::Seed(whole(a)?),
        "checkpoint" => SolverEdit::CheckpointInterval(whole(a)?),
        "timeScale" => SolverEdit::TimeScale(number(a)?),
        "method" => SolverEdit::Method(
            SolverMethod::from_word(&text(a)?).ok_or("method is rapier or avbd")?,
        ),
        "compute" => SolverEdit::Compute(
            crate::physics_items::SolverCompute::from_word(&text(a)?)
                .ok_or("compute is cpu or gpu")?,
        ),
        other => return Err(format!("Unknown solver setting {other}")),
    })
}

/// The handler of every `operandi.physics.*` registry entry.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let make = |role| -> Result<Option<Command>> {
        Ok(Some(Command::Physics(PhysicsCommand::Make {
            items: items_arg(e, a)?,
            role,
        })))
    };
    match name {
        "operandi.physics.makeDynamic" => make(BodyRole::Dynamic),
        "operandi.physics.makeKinematic" => make(BodyRole::Kinematic),
        "operandi.physics.makeCollider" => make(BodyRole::Collider),
        "operandi.physics.remove" => Ok(Some(Command::Physics(PhysicsCommand::Remove {
            items: items_arg(e, a)?,
        }))),
        "operandi.physics.set" => Ok(Some(Command::Physics(PhysicsCommand::EditBody {
            items: items_arg(e, a)?,
            edit: body_edit(a)?,
        }))),
        "operandi.physics.solver.add" => Ok(Some(Command::Physics(PhysicsCommand::AddSolver))),
        "operandi.physics.rule.add"
        | "operandi.physics.rule.set"
        | "operandi.physics.rule.remove" => crate::physics_rules::rule_command(e, name, a),
        "operandi.physics.solver.set" => Ok(Some(Command::Physics(PhysicsCommand::EditSolver {
            item: solver_arg(e, a)?,
            edit: solver_edit(a)?,
        }))),
        "operandi.physics.bake" => Ok(Some(Command::Physics(PhysicsCommand::Bake {
            items: match id_arg(a, "item")? {
                Some(id) => vec![id],
                None => Vec::new(),
            },
        }))),
        "operandi.physics.simulate" => {
            let to = match a.get("frame") {
                None | Some(Value::Null) => None,
                Some(_) => whole_arg(a, "frame")?,
            };
            e.physics_simulate_headless(to)?;
            Ok(None)
        }
        "operandi.physics.cancel" => {
            e.physics.ask_cancel()?;
            Ok(None)
        }
        "operandi.physics.clearCache" => {
            e.physics_clear_cache()?;
            Ok(None)
        }
        "operandi.physics.query"
        | "operandi.physics.events"
        | "operandi.physics.points"
        | "operandi.physics.rules" => Ok(None),
        "operandi.physics.shatter" => crate::physics_shatter::run(e, a),
        "operandi.physics.replicas.freeze" => {
            Ok(Some(Command::Physics(PhysicsCommand::FreezeReplicas {
                items: items_arg(e, a)?,
            })))
        }
        _ if name.starts_with("operandi.physics.particles.")
            || name.starts_with("operandi.physics.emitter.") =>
        {
            crate::physics_particle_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.cloth.") => {
            crate::physics_cloth_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.continuum.") => {
            crate::physics_continua_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.smoke.") => {
            crate::physics_smoke_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.surface.") => {
            crate::physics::physics_surface_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.whitewater.") => {
            crate::physics::physics_whitewater_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.world.") => {
            crate::physics::physics_world_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.force.") => {
            crate::physics_force_commands::run(e, name, a)
        }
        _ if name.starts_with("operandi.physics.constraint.")
            || name == "operandi.physics.glue" =>
        {
            crate::physics_constraint_commands::run(e, name, a)
        }
        _ => Err(format!("Unknown physics command {name}")),
    }
}

/// `operandi.physics.query`: every solver and body, with the cache's state.
pub fn answer(e: &Editor, name: &str, a: &Args) -> Option<Result<String>> {
    if let Some(answer) = crate::physics::physics_points_commands::answer(e, name, a) {
        return Some(answer);
    }
    if name == "operandi.physics.events" {
        return Some(crate::physics_force_commands::events_answer(e, a));
    }
    if name != "operandi.physics.query" {
        return None;
    }
    let solvers: Vec<Value> = e
        .scene
        .dynamics_solvers()
        .map(|item| {
            let s = item.dynamics_solver().expect("filtered");
            let (start, end) = solver_range(&e.scene, s);
            let cache = e.physics_cache_summary(item.id);
            json!({
                "item": item.id,
                "name": item.name,
                "enable": s.enabled,
                "start": start,
                "end": end,
                "substeps": s.substeps,
                "iterations": s.iterations,
                "gravity": [s.gravity.x, s.gravity.y, s.gravity.z],
                "seed": s.seed,
                "checkpoint": s.checkpoint_interval,
                "rules": crate::physics_rules::query(&s.rules),
                "method": s.method.word(),
                "compute": s.compute.word(),
                "output": s.output().word(),
                "cache": cache,
            })
        })
        .collect();
    let bodies: Vec<Value> = e
        .scene
        .items
        .iter()
        .filter_map(|item| {
            let b = item.physics_body()?;
            let mut row = json!({
                "item": item.id,
                "name": item.name,
                "type": b.role.word(),
                "shape": b.shape.word(),
                "massMode": match b.mass_mode { MassMode::Density => "density", MassMode::Mass => "mass" },
                "density": b.density,
                "mass": b.mass,
                "friction": b.friction,
                "bounce": b.restitution,
                "margin": b.margin,
                "velocity": [b.velocity.x, b.velocity.y, b.velocity.z],
                "spin": [b.spin.x, b.spin.y, b.spin.z],
                "sleep": b.may_sleep,
                "asleep": b.start_asleep,
                "reshape": b.reshape,
                "linearDamping": b.linear_damping,
                "angularDamping": b.angular_damping,
                "gravityScale": b.gravity_scale,
                "group": b.group,
                "filter": b.filter,
                "size": b.size,
                "solver": e.scene.solver_of(item),
                "goal": b.goal,
                "goalStrength": b.goal_stiffness,
                "goalDamping": b.goal_damping,
                "goalTurn": b.goal_turn,
                "link": b.link,
                "linkClosed": b.link_closed,
            });
            // Apart: one json! this long passes the macro's recursion limit.
            row["temperature"] = json!(b.temperature);
            Some(row)
        })
        .collect();
    let constraints = crate::physics_constraint_commands::query(e);
    let forces = crate::physics_force_commands::query(e);
    let (particles, emitters) = crate::physics_particle_commands::query(e);
    let (smoke_domains, smoke_sources) = crate::physics_smoke_commands::query(e);
    Some(Ok(json!({
        "solvers": solvers,
        "bodies": bodies,
        "constraints": constraints,
        "forces": forces,
        "particles": particles,
        "emitters": emitters,
        "cloths": crate::physics_cloth_commands::query(e),
        "continua": crate::physics_continua_commands::query(e),
        "smokeDomains": smoke_domains,
        "smokeSources": smoke_sources,
        "particleSurfaces": crate::physics::physics_surface_commands::query(e),
        "whitewaters": crate::physics::physics_whitewater_commands::query(e),
        "worlds": crate::physics::physics_world_commands::query(e),
    })
    .to_string()))
}
