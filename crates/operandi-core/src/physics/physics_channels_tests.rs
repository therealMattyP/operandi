//! The choice channels' words follow each choice's own `ALL` order, so a
//! keyed choice (stored as its index) and a script word name the same
//! setting.
use super::*;

#[test]
fn choice_words_follow_each_choice_list() {
    let words = |all: &[&str]| all.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let method: Vec<String> = SolverMethod::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(METHOD_WORDS), method);
    let compute: Vec<String> = SolverCompute::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(COMPUTE_WORDS), compute);
    let kind: Vec<String> = ForceType::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(FORCE_TYPE_WORDS), kind);
    let falloff: Vec<String> = FalloffKind::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(FALLOFF_WORDS), falloff);
    let curve: Vec<String> = FalloffCurve::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(CURVE_WORDS), curve);
    use crate::physics::{physics_body_channels as body, physics_emitter_channels as emitter};
    use crate::physics_items::{BodyRole, ColliderChoice};
    use crate::physics_particles::EmitterShape;
    let role: Vec<String> = BodyRole::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(body::ROLE_WORDS), role);
    let shape: Vec<String> = ColliderChoice::ALL
        .iter()
        .map(|m| m.word().into())
        .collect();
    assert_eq!(words(body::SHAPE_WORDS), shape);
    assert_eq!(body::MASS_MODE_WORDS.len(), body::MASS_MODES.len());
    let emit: Vec<String> = EmitterShape::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(emitter::SHAPE_WORDS), emit);
}

#[test]
fn channel_names_are_unique_and_prefixed() {
    use crate::physics::physics_body_channels::BODY;
    use crate::physics::physics_emitter_channels::EMITTER;
    let tables = [SOLVER, FORCE, BODY, EMITTER];
    let mut names: Vec<&str> = tables
        .iter()
        .flat_map(|t| t.iter().map(|c| c.name))
        .collect();
    assert!(SOLVER.iter().all(|c| c.name.starts_with("solver")));
    assert!(FORCE.iter().all(|c| c.name.starts_with("force")));
    assert!(BODY.iter().all(|c| c.name.starts_with("body")));
    assert!(EMITTER.iter().all(|c| c.name.starts_with("emitter")));
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}

#[test]
fn simulation_choice_words_follow_each_choice_list() {
    use crate::physics::physics_cloth::ClothMethod;
    use crate::physics::physics_constraints::ConstraintType;
    use crate::physics::physics_continua::{ContinuumKind, ContinuumMethod};
    use crate::physics::{
        physics_cloth_channels as cloth, physics_constraint_channels as constraint,
        physics_continuum_channels as continuum,
    };
    let words = |all: &[&str]| all.iter().map(|w| w.to_string()).collect::<Vec<_>>();
    let joint: Vec<String> = ConstraintType::ALL
        .iter()
        .map(|m| m.word().into())
        .collect();
    assert_eq!(words(constraint::TYPE_WORDS), joint);
    let method: Vec<String> = ClothMethod::ALL.iter().map(|m| m.name().into()).collect();
    assert_eq!(words(cloth::METHOD_WORDS), method);
    let kind: Vec<String> = ContinuumKind::ALL.iter().map(|m| m.word().into()).collect();
    assert_eq!(words(continuum::KIND_WORDS), kind);
    let solve: Vec<String> = ContinuumMethod::ALL
        .iter()
        .map(|m| m.word().into())
        .collect();
    assert_eq!(words(continuum::METHOD_WORDS), solve);
    let burn: Vec<String> = (crate::physics_smoke::BurnMode::ALL.iter())
        .map(|m| m.word().into())
        .collect();
    assert_eq!(
        words(crate::physics::physics_smoke_channels::BURN_WORDS),
        burn
    );
}

#[test]
fn simulation_channel_names_are_unique_and_prefixed() {
    use crate::physics::physics_body_channels::BODY;
    use crate::physics::physics_cloth_channels::CLOTH;
    use crate::physics::physics_constraint_channels::CONSTRAINT;
    use crate::physics::physics_continuum_channels::CONTINUUM;
    use crate::physics::physics_emitter_channels::EMITTER;
    use crate::physics::physics_particles_channels::PARTICLES;
    use crate::physics::physics_smoke_channels::{DOMAIN, SOURCE};
    use crate::physics::physics_surface_channels::SURFACE;
    let prefixed: [(&[Channel], &str); 7] = [
        (PARTICLES, "particles"),
        (CONSTRAINT, "constraint"),
        (CLOTH, "cloth"),
        (CONTINUUM, "continuum"),
        (DOMAIN, "smoke"),
        (SOURCE, "smokeSource"),
        (SURFACE, "surface"),
    ];
    for (table, prefix) in prefixed {
        assert!(table.iter().all(|c| c.name.starts_with(prefix)), "{prefix}");
    }
    // A domain channel never takes the source's prefix.
    assert!(DOMAIN.iter().all(|c| !c.name.starts_with("smokeSource")));
    let tables = [
        SOLVER, FORCE, BODY, EMITTER, PARTICLES, CONSTRAINT, CLOTH, CONTINUUM, DOMAIN, SOURCE,
        SURFACE,
    ];
    let mut names: Vec<&str> = tables
        .iter()
        .flat_map(|t| t.iter().map(|c| c.name))
        .collect();
    let count = names.len();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), count);
}
