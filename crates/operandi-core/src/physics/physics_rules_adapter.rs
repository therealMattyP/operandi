//! A Dynamics Solver's rules into the physics setup (physics_rules.rs to
//! operandi-physics' rules.rs): each rule on a Particles item, Material
//! Body, cloth or dynamic body of this solver (or the solver itself, for
//! all its dynamic bodies) becomes a `RuleDesc`, every item a `near()`
//! names gets a track of its world position for every frame, and every
//! item a field function (`density()`, `dist()`, ...) names becomes the
//! smoke domain or body it reads. A rule the solver can't run is left out
//! and reported.
use operandi_physics as op;

use crate::physics_adapter::SolverSetup;
use crate::physics_rules::SimRule;
use crate::{Result, Scene};

/// Adds the enabled rules of `solver` (taken from `scene` at its start
/// frame) to `out`. `scene` is the scene without shown simulation.
pub(crate) fn add_rules(
    scene: &Scene,
    solver: u64,
    rules: &[SimRule],
    out: &mut SolverSetup,
) -> Result<()> {
    let mut descs = Vec::new();
    for (n, r) in rules.iter().enumerate().filter(|(_, r)| r.enabled) {
        let label = format!("Rule {}", n + 1);
        match desc(scene, solver, r, &label, out) {
            Ok(d) => descs.push(d),
            Err(e) => out.problems.push(format!("{label}: {e}")),
        }
    }
    sample_points(scene, &out.setup.settings, &mut descs)?;
    out.setup.rules = descs;
    Ok(())
}

fn desc(
    scene: &Scene,
    solver: u64,
    r: &SimRule,
    label: &str,
    out: &SolverSetup,
) -> Result<op::rules::RuleDesc> {
    let id = r.target.ok_or("pick a Target")?;
    let setup = &out.setup;
    // Only a rule can name a constraint; it has no elements to emit from.
    let joint =
        (setup.constraints.iter()).any(|c| c.id.0 == id && c.kind != op::ConstraintKind::Bond);
    let target = if joint {
        op::rules::RuleTarget::Constraint(op::ConstraintId(id))
    } else {
        target_of(scene, solver, id, setup)?
    };
    if r.every_substep && !matches!(target, op::rules::RuleTarget::Particles(_)) {
        return Err("Every Substep works on rules on particles only".into());
    }
    let mut points = Vec::new();
    let mut fields = Vec::new();
    for text in [&r.when, &r.to] {
        if text.trim().is_empty() {
            continue;
        }
        let parsed = op::expr::parse(text).map_err(|e| e.to_string())?;
        add_fields(scene, setup, &parsed, &mut fields)?;
        for name in parsed.points {
            if points.iter().any(|p: &op::rules::RulePoint| p.name == name) {
                continue;
            }
            let Some(item) = scene.items.iter().find(|i| i.name == name) else {
                return Err(format!("near({name}): there is no item named {name}"));
            };
            points.push(op::rules::RulePoint {
                name,
                first_frame: setup.settings.frame_start,
                positions: Vec::new(),
                follows: follows(item.id, setup),
            });
        }
    }
    Ok(op::rules::RuleDesc {
        every_substep: r.every_substep,
        name: label.to_string(),
        target,
        when: r.when.clone(),
        set: r.set.clone(),
        to: r.to.clone(),
        points,
        fields,
    })
}

/// How this solver moves item `id`, if it does: `near()` then measures
/// to where the simulation has it, not to its own animation (#2515).
fn follows(id: u64, setup: &op::SimSetup) -> Option<op::rules::PointSource> {
    let dynamic = |b: &op::BodyDesc| b.id.0 == id && b.kind == op::BodyKind::Dynamic;
    if setup.bodies.iter().any(dynamic) {
        return Some(op::rules::PointSource::Body(op::BodyId(id)));
    }
    let cloth = setup.cloths.iter().find(|c| c.id.0 == id)?;
    Some(op::rules::PointSource::Cloth {
        id: cloth.id,
        start: op::rules::centre(&cloth.points),
    })
}

/// Adds the smoke domains, bodies and liquids `parsed`'s field functions name to
/// `out` (each once); refuses an item that isn't one this solver
/// simulates, and a function that reads the other kind.
fn add_fields(
    scene: &Scene,
    setup: &op::SimSetup,
    parsed: &op::expr::Parsed,
    out: &mut Vec<op::rule_fields::RuleField>,
) -> Result<()> {
    use op::rule_fields::FieldSource;
    for (k, read) in parsed.field_reads() {
        let name = &parsed.fields[k];
        let call = format!("{}({name})", read.name());
        let id = (scene.items.iter())
            .find(|i| i.name == *name)
            .map(|i| i.id)
            .ok_or_else(|| format!("{call}: there is no item named {name}"))?;
        let source = if setup.smokes.iter().any(|s| s.id.0 == id) {
            FieldSource::Smoke(op::SmokeId(id))
        } else if setup.bodies.iter().any(|b| b.id.0 == id) {
            FieldSource::Body(op::BodyId(id))
        } else if setup.flips.iter().any(|l| l.id.0 == id) {
            FieldSource::Liquid(op::FlipId(id))
        } else {
            return Err(format!("{call}: {name} isn't simulated by this solver"));
        };
        if !read.reads(source) {
            // Item types are capitalised in the app's words.
            let wants = read.wants().replace("smoke domain", "Smoke Domain");
            return Err(format!("{call}: {name} isn't {wants}"));
        }
        if !out.iter().any(|f| f.name == *name) {
            out.push(op::rule_fields::RuleField {
                name: name.clone(),
                source,
            });
        }
    }
    Ok(())
}

/// The elements of item `id` in `setup` (a rule's target or what an
/// emitter emits from): the dynamic bodies for the solver itself.
pub(crate) fn target_of(
    scene: &Scene,
    solver: u64,
    id: u64,
    setup: &op::SimSetup,
) -> Result<op::rules::RuleTarget> {
    let dynamic = |b: &&op::BodyDesc| b.id.0 == id && b.kind == op::BodyKind::Dynamic;
    Ok(if id == solver {
        op::rules::RuleTarget::Bodies
    } else if setup.bodies.iter().any(|b| dynamic(&b)) {
        op::rules::RuleTarget::Body(op::BodyId(id))
    } else if setup.particles.iter().any(|p| p.id.0 == id) {
        op::rules::RuleTarget::Particles(op::ParticleSystemId(id))
    } else if setup.mpms.iter().any(|m| m.id.0 == id) {
        op::rules::RuleTarget::Material(op::MpmId(id))
    } else if setup.cloths.iter().any(|c| c.id.0 == id) {
        op::rules::RuleTarget::Cloth(op::ClothId(id))
    } else if setup.flips.iter().any(|f| f.id.0 == id) {
        op::rules::RuleTarget::Liquid(op::FlipId(id))
    } else if setup.whitewaters.iter().any(|w| w.id.0 == id) {
        op::rules::RuleTarget::Whitewater(op::WhitewaterId(id))
    } else {
        let name = scene
            .item(id)
            .map_or("its target".to_string(), |i| i.name.clone());
        return Err(format!("{name} isn't simulated by this solver"));
    })
}

/// Fills every rule point with the named item's world position, frame by
/// frame over the solver's range (one position when nothing is animated).
fn sample_points(
    scene: &Scene,
    settings: &op::SolverSettings,
    descs: &mut [op::rules::RuleDesc],
) -> Result<()> {
    if descs.iter().all(|d| d.points.is_empty()) {
        return Ok(());
    }
    let frames: Vec<i32> = if scene.animation.channels.is_empty() {
        vec![settings.frame_start]
    } else {
        (settings.frame_start..=settings.frame_end).collect()
    };
    for frame in frames {
        let posed = crate::animation::evaluate_at(scene, scene.time.rate.tick_of(frame.into()));
        for p in descs.iter_mut().flat_map(|d| d.points.iter_mut()) {
            let id = (posed.items.iter())
                .find(|i| i.name == p.name)
                .map(|i| i.id)
                .ok_or_else(|| format!("near({0}): there is no item named {0}", p.name))?;
            let at = posed.world_matrix(id)?.w_axis.truncate();
            p.positions.push(at.as_vec3().to_array());
        }
    }
    Ok(())
}
