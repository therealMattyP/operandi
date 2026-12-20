//! Guide positions and module lists adapted from ACS3's Biped_Game,
//! Biped_Unreal and Biped_Adv rig presets at 6805cdf6.
//! Copyright (c) 2024 Lukasz Pazera, MIT (LICENSES/MIT-AutoCharacterSystem.txt).

use super::acs3_modules::ModuleInstance;
use super::acs3_muscle_joint;
use super::acs3_templates::{Template, TemplateGuide};
use crate::acs3_biped;
use crate::character_rig::{BipedOptions, Side};
use glam::DVec3;

pub const GAME_TEMPLATE: Template = Template {
    preset: "acs3BipedGame",
    names: &["bipedGame", "biped game"],
    label: "Biped Game",
    guides: game_guides,
    modules: game_modules,
    options: || BipedOptions {
        spine: 2,
        upper_arm_twist: 1,
        forearm_twist: 1,
        thigh_twist: 1,
        ..acs3_biped::default_options()
    },
    ..acs3_biped::TEMPLATE
};

pub const UNREAL_TEMPLATE: Template = Template {
    preset: "acs3BipedUnreal",
    names: &["bipedUnreal", "biped unreal"],
    label: "Biped Unreal",
    ..GAME_TEMPLATE
};

pub const TEMPLATE: Template = Template {
    preset: "acs3BipedAdv",
    names: &["bipedAdv", "biped advanced", "biped adv"],
    label: "Biped Advanced",
    guides: advanced_guides,
    modules: advanced_modules,
    ..acs3_biped::TEMPLATE
};

// All four upstream non-retargeted Bipeds share a 2 m reference height.
const HEIGHT: f64 = 2.;
const GAME_VERTEBRA_2_Y: f64 = 1.349469;
const MUSCLES: [(&str, [f64; 3], [f64; 3]); 2] = [
    (
        "pectoralisMajor",
        [0.042, 1.44, 0.065],
        [0.262980, 1.549005, -0.040402],
    ),
    (
        "shoulderPad",
        [0.061, 1.479, -0.205],
        [0.270287, 1.551708, -0.076749],
    ),
];

fn face(role: &str) -> bool {
    matches!(
        role.split('.').next(),
        Some("jaw" | "eyes" | "eyeball" | "eyesAssembly")
    )
}

fn game_guides(o: &BipedOptions) -> Vec<TemplateGuide> {
    let mut guides = acs3_biped::guides(o.spine);
    guides.retain(|g| !face(&g.0));
    if o.spine == 2
        && let Some(g) = guides.iter_mut().find(|g| g.0 == "spine.C.vertebra2")
    {
        g.2.y = GAME_VERTEBRA_2_Y / HEIGHT;
    }
    guides
}

fn advanced_guides(o: &BipedOptions) -> Vec<TemplateGuide> {
    let mut guides = acs3_biped::guides(o.spine);
    for side in [Side::Left, Side::Right] {
        for (name, head, tail) in MUSCLES {
            let m = acs3_muscle_joint::instance(name, side);
            let parent = Some("spine.C.chest".into());
            let x = if side == Side::Left { 1. } else { -1. };
            let mirrored = DVec3::new(x, 1., 1.);
            guides.push((
                m.role("head"),
                parent,
                DVec3::from(head) * mirrored / HEIGHT,
            ));
            guides.push((
                m.role("tail"),
                Some(m.role("head")),
                DVec3::from(tail) * mirrored / HEIGHT,
            ));
        }
    }
    guides
}

// The Base and Eyes assembly have no bind or FK output of their own.
// Their controllers are built by the existing Base and aim stages.
fn assembly(name: &str, kind: &str) -> ModuleInstance {
    ModuleInstance {
        name: name.into(),
        kind: kind.into(),
        side: Side::Centre,
        plug: None,
        owner: None,
        twin: None,
        options: vec![],
        count: 0,
        tip: None,
        controller: false,
    }
}

fn game_modules() -> Vec<ModuleInstance> {
    let mut modules = acs3_biped::module_list();
    modules.retain(|m| !face(&m.name));
    modules.insert(0, assembly("base", "base"));
    modules
}

fn advanced_modules() -> Vec<ModuleInstance> {
    let mut modules = acs3_biped::module_list();
    modules.insert(0, assembly("base", "base"));
    modules.push(assembly("eyesAssembly", "std.eyes"));
    for side in [Side::Left, Side::Right] {
        for (name, _, _) in MUSCLES {
            modules.push(acs3_muscle_joint::instance(name, side));
        }
    }
    modules
}
