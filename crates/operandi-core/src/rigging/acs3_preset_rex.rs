//! Rex preset (R2). Guide and module data from Auto Character System 3
//! by Lukasz Pazera (github.com/lukpazera/AutoCharacterSystem at 6805cdf6),
//! Copyright (c) 2024 Lukasz Pazera, MIT: LICENSES/MIT-AutoCharacterSystem.txt.

use crate::character_rig::Side::{self, Centre as C, Left as L, Right as R};
use crate::rigging::acs3_modules::{ARM, ModuleInstance};
use crate::rigging::acs3_preset_quadruped::{
    Guides, bilateral, body, chain, chain_guides, guide, head, head_guides, module, neck,
    normalize_guides, shoulder, spine_guides,
};
use crate::rigging::acs3_quad_leg as leg;
use crate::rigging::acs3_templates::Template;
use glam::DQuat;

pub const PRESET: &str = "rex";
/// Reference size stored in Rex.lxp, in metres.
pub const HEIGHT: f64 = 3.0;

pub const TEMPLATE: Template = Template {
    preset: PRESET,
    names: &["rex"],
    label: "Rex",
    guides: |o| guides(o.spine),
    modules: module_list,
    options: crate::character_rig::BipedOptions::default,
    ..super::acs3_preset_quadruped::TEMPLATE
};

pub fn module_list() -> Vec<ModuleInstance> {
    let mut list = body();
    for side in [R, L] {
        list.push(leg::module("leg", side, ("spine.C", "root")));
    }
    for side in [R, L] {
        let id = side.token();
        list.push(shoulder(side, format!("arm.{id}.arm")));
        let mut arm = module("arm", ARM, side, Some((&format!("shoulder.{id}"), "base")));
        arm.options = vec!["upperArmTwist".into(), "forearmTwist".into()];
        let owner = arm.id();
        list.push(arm);
        for name in ["thumb", "index", "middle"] {
            let mut digit = chain(name, side, (&owner, "hand"), 2);
            digit.owner = Some(owner.clone());
            list.push(digit);
        }
    }
    list.push(neck(1));
    list.extend(head("end"));
    list.push(chain("tail1", C, ("spine.C", "root"), 3));
    list.push(chain("tail2", C, ("tail1.C", "seg3"), 3));
    list
}

const LEG: [[f64; 3]; 8] = [
    [-0.437358, 1.810000, 0.090000],
    [-0.437358, 1.146268, 0.385453],
    [-0.437358, 0.576409, -0.002493],
    [-0.437358, 0.222073, 0.038582],
    [-0.437358, 0.147811, 0.211088],
    [-0.437358, 0.033562, 0.347553],
    [-0.437358, 0.005000, 0.043501],
    [-0.437358, 0.005000, 0.375000],
];

pub fn guides(n: u32) -> Guides {
    let mut out = Vec::new();
    guide(&mut out, "root.C.main", None, [0., 1.83, 0.021]);
    spine_guides(
        &mut out,
        n,
        [
            [0., 1.885, -0.075],
            [0., 2.001869, 0.127423],
            [0., 2.081644, 0.265598],
            [0., 2.171582, 0.421375],
            [0., 2.261520, 0.577153],
            [0., 2.388653, 0.797353],
        ],
    );
    for side in [R, L] {
        leg::guides(&mut out, "leg", side, "spine.C.root", LEG);
        arm_guides(&mut out, side);
    }
    chain_guides(
        &mut out,
        "neck",
        C,
        "spine.C.chest",
        &[[0., 2.435, 0.860], [0., 2.568835, 1.040868]],
    );
    head_guides(
        &mut out,
        [
            [0., 2.630, 1.089],
            [0., 2.630, 1.824],
            [0., 2.465, 1.120],
            [0., 2.465, 1.815],
        ],
    );
    chain_guides(
        &mut out,
        "tail1",
        C,
        "spine.C.root",
        &[
            [0., 1.775, -0.220],
            [0., 1.692926, -0.441108],
            [0., 1.644053, -0.692179],
            [0., 1.649233, -0.916730],
        ],
    );
    chain_guides(
        &mut out,
        "tail2",
        C,
        "tail1.C.seg3",
        &[
            [0., 1.655, -0.945],
            [0., 1.728402, -1.188181],
            [0., 1.905374, -1.524494],
            [0., 2.133960, -1.885012],
        ],
    );
    normalize_guides(&mut out, HEIGHT);
    out
}

fn arm_guides(out: &mut Guides, side: Side) {
    let s = side.token();
    bilateral(
        out,
        "shoulder",
        side,
        &[("base", Some("spine.C.chest"), [-0.046, 2.274, 0.745])],
    );
    bilateral(
        out,
        "arm",
        side,
        &[
            (
                "arm",
                Some(&format!("shoulder.{s}.base")),
                [-0.229470, 2.150000, 0.785000],
            ),
            (
                "forearm",
                Some(&format!("arm.{s}.arm")),
                [-0.326684, 2.009027, 0.768448],
            ),
            (
                "hand",
                Some(&format!("arm.{s}.forearm")),
                [-0.325874, 1.969266, 0.975594],
            ),
            (
                "handTip",
                Some(&format!("arm.{s}.hand")),
                [-0.310538, 1.940424, 1.082667],
            ),
        ],
    );
    let hand = format!("arm.{s}.hand");
    chain_guides(
        out,
        "thumb",
        side,
        &hand,
        &[
            [-0.278222, 1.977881, 1.058261],
            [-0.213496, 1.986341, 1.081108],
            [-0.146919, 1.928072, 1.083795],
        ],
    );
    chain_guides(
        out,
        "index",
        side,
        &hand,
        &[
            [-0.293484, 1.945203, 1.111668],
            [-0.287192, 1.946845, 1.174322],
            [-0.246186, 1.885488, 1.225075],
        ],
    );
    chain_guides(
        out,
        "middle",
        side,
        &hand,
        &[
            [-0.356788, 1.923176, 1.106501],
            [-0.369106, 1.900058, 1.169916],
            [-0.363191, 1.840506, 1.224193],
        ],
    );
}

pub(crate) fn guide_turn(role: &str) -> DQuat {
    use std::f64::consts::PI;
    match role {
        "spine.C.root" => DQuat::from_rotation_x(-PI / 6.),
        "tail1.C.seg1" => DQuat::from_rotation_y(PI) * DQuat::from_rotation_x(0.270526),
        "tail2.C.seg1" => DQuat::from_rotation_y(PI) * DQuat::from_rotation_x(-0.29146),
        _ => DQuat::IDENTITY,
    }
}

/// RX-01. Keep the common arm module, with Rex's lighter default setup.
pub(crate) fn arm_panel_defaults(
    scene: &mut crate::Scene,
    before: &crate::character_rig::CharacterRig,
) -> crate::Result<()> {
    if before.preset != PRESET {
        return Ok(());
    }
    use super::acs3_links as links;
    let rig = scene
        .character_rig(before.root)
        .ok_or("No such rig")?
        .clone();
    for arm in rig.modules_of_kind(ARM) {
        let role = arm.role("panel");
        let Some(panel) = rig.controller(&role) else {
            continue;
        };
        for channel in [
            links::percent("ArmMinimumTwist", "Upper Arm Minimum Twist", 0.25),
            links::percent("ForearmMinimumTwist", "Forearm Minimum Twist", 0.25),
            links::percent("SoftIK", "Soft IK", 0.01),
        ] {
            links::ensure_channel(scene, panel, channel);
            if before.controller(&role).is_none()
                && let Some(value) = scene.animation.rig.user_channel_mut(panel, channel.name)
            {
                value.set(channel.name, channel.default)?;
            }
        }
    }
    Ok(())
}
