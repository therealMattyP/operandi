//! Simulation rules on a Dynamics Solver (`DynamicsSolver::rules`,
//! native version 163): once a frame, each rule sets a value (or a
//! velocity component) on the particles of a Particles item, the points
//! of a Material Body or the points of a cloth where its condition holds. The solver side is
//! operandi-physics' rules.rs; expressions are its expr.rs.
//!
//! Commands: `operandi.physics.rule.add`, `rule.set`, `rule.remove`.
//! Every name and the expression language are Operandi's own and
//! *provisional* (PHYS-Q30).
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use crate::physics_commands::PhysicsCommand;
use crate::physics_items::{BodyRole, SolverEdit};
use crate::{Command, Editor, Result, Scene};

/// The most rules one solver holds.
pub const MAX_RULES: usize = 64;
/// The longest condition or expression, characters (the solver's limit).
pub const MAX_TEXT: usize = 2000;

/// One rule.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SimRule {
    pub enabled: bool,
    /// The Particles item, Material Body or cloth it changes.
    pub target: Option<u64>,
    /// Where it applies; empty for everywhere.
    pub when: String,
    /// The value it sets, or vx, vy, vz.
    pub set: String,
    /// The new value.
    pub to: String,
    /// Runs after every substep instead of once a frame; particles only
    /// (native version 191, PHYS-Q43).
    #[serde(skip_serializing_if = "is_false")]
    pub every_substep: bool,
}

fn is_false(v: &bool) -> bool {
    !*v
}

impl Default for SimRule {
    fn default() -> Self {
        Self {
            enabled: true,
            target: None,
            when: String::new(),
            set: "heat".into(),
            to: "1".into(),
            every_substep: false,
        }
    }
}

/// One part of a rule a command or a row changes.
#[derive(Clone, Debug, PartialEq)]
pub enum RulePart {
    Enabled(bool),
    Target(Option<u64>),
    When(String),
    Set(String),
    To(String),
    EverySubstep(bool),
}

impl RulePart {
    pub fn apply(&self, r: &mut SimRule) {
        match self {
            RulePart::Enabled(v) => r.enabled = *v,
            RulePart::Target(v) => r.target = *v,
            RulePart::When(v) => r.when = v.clone(),
            RulePart::Set(v) => r.set = v.clone(),
            RulePart::To(v) => r.to = v.clone(),
            RulePart::EverySubstep(v) => r.every_substep = *v,
        }
    }
}

/// Refuses a list of rules the solver could never run: too many, a text
/// too long, a name that can't be written, or (with physics) an
/// expression that doesn't parse.
pub fn check(rules: &[SimRule]) -> Result<()> {
    if rules.len() > MAX_RULES {
        return Err(format!("A solver holds at most {MAX_RULES} rules"));
    }
    for (n, r) in rules.iter().enumerate() {
        let n = n + 1;
        let writable = matches!(r.set.as_str(), "vx" | "vy" | "vz")
            || (crate::physics_values::check(&r.set, None).is_ok()
                && !matches!(r.set.as_str(), "x" | "y" | "z" | "speed" | "age" | "id"));
        if !writable {
            return Err(format!(
                "Rule {n}: Set is a value name (letters, digits and _) or vx, vy, vz, not {:?}",
                r.set
            ));
        }
        for (what, text) in [("When", &r.when), ("To", &r.to)] {
            if text.chars().count() > MAX_TEXT {
                return Err(format!("Rule {n}: {what} is at most {MAX_TEXT} characters"));
            }
        }
        #[cfg(feature = "physics")]
        {
            if !r.when.trim().is_empty()
                && let Err(e) = operandi_physics::expr::parse(&r.when)
            {
                return Err(format!("Rule {n}: When: {e}"));
            }
            if let Err(e) = operandi_physics::expr::parse(&r.to) {
                return Err(format!("Rule {n}: To: {e}"));
            }
        }
    }
    Ok(())
}

/// Whether item `id` is something a rule can change: a Particles item, a
/// Material Body (liquids too, PHYS-Q41), a cloth, a Whitewater (its
/// spray, foam and bubbles), a dynamic body, or a Dynamics Solver (all its dynamic bodies, PHYS-Q40).
pub fn can_target(scene: &Scene, id: u64) -> bool {
    scene.item(id).is_some_and(|i| {
        i.is_particles()
            || i.continuum().is_some()
            || i.is_cloth()
            || i.whitewater().is_some()
            || i.is_dynamics_solver()
            || (i.physics_body()).is_some_and(|b| b.role == BodyRole::Dynamic)
            || (i.physics_constraint())
                .is_some_and(|c| c.kind != crate::physics_constraints::ConstraintType::Bond)
    })
}

type Args = Map<String, Value>;

fn text_arg(a: &Args, name: &str) -> Option<String> {
    match a.get(name)? {
        Value::String(s) => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn target_arg(scene: &Scene, a: &Args) -> Result<Option<u64>> {
    let id = match a.get("target") {
        None | Some(Value::Null) => return Ok(None),
        Some(Value::String(s)) if s.eq_ignore_ascii_case("none") => return Ok(None),
        Some(Value::Number(n)) => n.as_u64(),
        Some(Value::String(s)) => s.trim().parse().ok(),
        _ => None,
    }
    .ok_or("target is an item id")?;
    if !can_target(scene, id) {
        return Err(
            "A rule's target is a Particles item, a Material Body, a cloth, a dynamic body, a constraint or the Dynamics Solver"
                .into(),
        );
    }
    Ok(Some(id))
}

fn index_arg(a: &Args, len: usize) -> Result<usize> {
    let n = (a.get("index"))
        .and_then(|v| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok()))
        .ok_or("index is the rule's number, from 1")? as usize;
    if n == 0 || n > len {
        return Err(format!("The solver has no rule {n}"));
    }
    Ok(n - 1)
}

/// The solver's rules after `operandi.physics.rule.<name>` with `a`, as
/// one solver edit.
pub fn rule_command(e: &Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let item = crate::physics_commands::solver_arg(e, a)?;
    let mut rules = (e.scene.item(item))
        .and_then(|i| i.dynamics_solver())
        .ok_or("That item isn't a Dynamics Solver")?
        .rules
        .clone();
    match name {
        "operandi.physics.rule.add" => {
            let mut r = SimRule {
                target: target_arg(&e.scene, a)?,
                ..SimRule::default()
            };
            if let Some(t) = text_arg(a, "when") {
                r.when = t;
            }
            if let Some(t) = text_arg(a, "set") {
                r.set = t;
            }
            if let Some(t) = text_arg(a, "to") {
                r.to = t;
            }
            if a.contains_key("everySubstep") {
                let mut v = a.clone();
                v.insert("value".into(), a["everySubstep"].clone());
                r.every_substep = crate::physics_commands::boolean(&v)?;
            }
            rules.push(r);
        }
        "operandi.physics.rule.set" => {
            let at = index_arg(a, rules.len())?;
            let attr = a
                .get("attr")
                .and_then(Value::as_str)
                .ok_or("attr names the part")?;
            let value = || text_arg(a, "value").ok_or_else(|| "value is the new text".to_string());
            let part = match attr {
                "enable" => RulePart::Enabled(crate::physics_commands::boolean(a)?),
                "target" => {
                    let mut t = a.clone();
                    t.insert(
                        "target".into(),
                        a.get("value").cloned().unwrap_or(Value::Null),
                    );
                    RulePart::Target(target_arg(&e.scene, &t)?)
                }
                "when" => RulePart::When(value()?),
                "set" => RulePart::Set(value()?),
                "to" => RulePart::To(value()?),
                "everySubstep" => RulePart::EverySubstep(crate::physics_commands::boolean(a)?),
                other => {
                    return Err(format!(
                        "Unknown rule part {other}: enable, target, when, set, to or everySubstep"
                    ));
                }
            };
            part.apply(&mut rules[at]);
        }
        _ => {
            let at = index_arg(a, rules.len())?;
            rules.remove(at);
        }
    }
    Ok(Some(Command::Physics(PhysicsCommand::EditSolver {
        item,
        edit: SolverEdit::Rules(rules),
    })))
}

/// The rules as `operandi.physics.query` lists them.
pub fn query(rules: &[SimRule]) -> Value {
    (rules.iter().enumerate())
        .map(|(n, r)| {
            json!({
                "index": n + 1,
                "enable": r.enabled,
                "target": r.target,
                "when": r.when,
                "set": r.set,
                "to": r.to,
                "everySubstep": r.every_substep,
            })
        })
        .collect()
}
