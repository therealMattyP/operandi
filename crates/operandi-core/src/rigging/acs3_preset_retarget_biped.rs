//! Auto Rig's Retarget Biped, ported from Auto Character System 3, with
//! its Game and Unreal variants: the Biped's limbs, head and fingers on
//! an FK-chain spine with a separate Chest, plain-joint shoulders, the
//! Retarget Root (acs3_retarget_root.rs) and the Retargeting module
//! (acs3_retarget_skeleton.rs).
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). What comes from where (spec RB-01, RB-02):
//!
//! - `GUIDES`: `Presets/Rigs/Retarget_Biped.lxp`, every controller guide's
//!   setup-action world position divided by the preset's reference size
//!   (`rsRefSize` 1.72). Guides tied to another guide (Root Tip, Spine
//!   Tip, Neck Tip, Shoulder Tip, Eyes Main) are not guides here: their
//!   joints sit on the guide they follow.
//! - The Game and Unreal presets (`Retarget_Biped_Game.lxp`,
//!   `Retarget_Biped_Unreal.lxp`) have the same guides without the Jaw,
//!   Eyes and Eyeballs, and a two-segment spine (their Spine_Seg2 sits
//!   higher).
//! - Module kinds and plugs: each preset's `rs.module` items (`RSID`).
//!
//! PROVISIONAL (ACSF-Q61 in docs/SPECIFICATION_QUESTIONS.md): controller
//! looks reuse the Biped's sizes except where spec RB-03/RB-05 gives them.
use crate::acs3_biped::GuideDef;
use crate::acs3_controllers::{Look, circle, cube};
use crate::character_rig::{BipedOptions, Embed, Side};
use crate::rigging::acs3_modules::{
    ADV_JOINT, ARM, BIPED_LEG, BIPED_RETARGET, FK_CHAIN, JOINT, ModuleInstance, Plug, RETARGET_ROOT,
};
use crate::rigging::acs3_templates::{Template, TemplateGuide};
use glam::DVec3;

/// The preset name stored on a rig made from the Retarget Biped.
pub const PRESET: &str = "acs3RetargetBiped";
/// The Retarget Biped Game preset.
pub const GAME_PRESET: &str = "acs3RetargetBipedGame";
/// The Retarget Biped Unreal preset.
pub const UNREAL_PRESET: &str = "acs3RetargetBipedUnreal";

/// ACS3's rig kind id for all three (`rs.root` RSID).
pub const RIG_KIND: &str = "std.bipedRetarget";

/// The Retarget Biped in the preset table (acs3_templates.rs).
pub const TEMPLATE: Template = Template {
    preset: PRESET,
    names: &["retargetBiped", "retarget biped"],
    label: "Retarget Biped",
    rig_kind: RIG_KIND,
    guides: |o| guides(o, false),
    modules: || module_list(true),
    look,
    embed: embed_of,
    fields: &FIELDS,
    options: || options(3),
    serial_vertebrae: false,
};

/// The Retarget Biped Game preset: no face modules, a two-segment spine.
pub const GAME_TEMPLATE: Template = Template {
    preset: GAME_PRESET,
    names: &["retargetBipedGame", "retarget biped game"],
    label: "Retarget Biped Game",
    guides: |o| guides(o, true),
    modules: || module_list(false),
    options: || options(2),
    ..TEMPLATE
};

/// The Retarget Biped Unreal preset (the Game preset's modules and
/// guides; its Skeleton Bake preset names the joints for Unreal).
pub const UNREAL_TEMPLATE: Template = Template {
    preset: UNREAL_PRESET,
    names: &["retargetBipedUnreal", "retarget biped unreal"],
    label: "Retarget Biped Unreal",
    ..GAME_TEMPLATE
};

const fn g(
    module: &'static str,
    piece: &'static str,
    sided: bool,
    parent: Option<&'static str>,
    at: [f64; 3],
) -> GuideDef {
    GuideDef {
        module,
        piece,
        sided,
        parent,
        at,
    }
}

/// The Retarget Biped's guides, parents first (from
/// `Presets/Rigs/Retarget_Biped.lxp`, divided by its reference size 1.72).
#[rustfmt::skip]
pub const GUIDES: [GuideDef; 48] = [
    g("root", "baseEdit", false, None, [0.000000, 0.518624, 0.000000]),
    g("spine", "seg1", false, None, [0.000000, 0.570930, 0.000581]),
    g("spine", "seg2", false, Some("spine.seg1"), [0.000000, 0.619767, 0.000581]),
    g("spine", "seg3", false, Some("spine.seg1"), [0.000000, 0.674419, 0.000581]),
    g("chest", "main", false, None, [0.000000, 0.732578, 0.000284]),
    g("chest", "tip", false, Some("chest.main"), [0.000000, 0.827991, 0.000284]),
    g("neck", "seg1", false, None, [0.000000, 0.873256, -0.002326]),
    g("head", "base", false, None, [0.000000, 0.912209, 0.004651]),
    g("head", "tip", false, Some("head.base"), [0.000000, 0.912209, 0.073006]),
    g("jaw", "main", false, None, [0.000000, 0.892442, 0.029070]),
    g("jaw", "tip", false, Some("jaw.main"), [0.000000, 0.882889, 0.078215]),
    g("eyes", "base", false, None, [0.000000, 0.944767, 0.024419]),
    g("eyes", "tip", false, Some("eyes.base"), [0.000000, 0.944767, 0.104070]),
    g("eyeball", "main", true, Some("eyes.base"), [0.026285, 0.944767, 0.024419]),
    g("shoulder", "main", true, None, [0.015116, 0.797481, 0.008010]),
    g("arm", "arm", true, None, [0.129945, 0.797612, -0.007558]),
    g("arm", "forearm", true, Some("arm.arm"), [0.260172, 0.797612, -0.012209]),
    g("arm", "hand", true, Some("arm.arm"), [0.393125, 0.797612, -0.007558]),
    g("arm", "handTip", true, Some("arm.hand"), [0.442847, 0.797612, -0.007558]),
    g("thumb", "seg1", true, Some("arm.hand"), [0.412842, 0.797612, 0.014226]),
    g("thumb", "seg2", true, Some("thumb.seg1"), [0.438576, 0.797612, 0.028603]),
    g("thumb", "seg3", true, Some("thumb.seg1"), [0.454713, 0.797612, 0.037619]),
    g("thumb", "tip", true, Some("thumb.seg1"), [0.468190, 0.797612, 0.045148]),
    g("index", "seg1", true, Some("arm.hand"), [0.444206, 0.797612, 0.011287]),
    g("index", "seg2", true, Some("index.seg1"), [0.468988, 0.797612, 0.016104]),
    g("index", "seg3", true, Some("index.seg1"), [0.484562, 0.797612, 0.019131]),
    g("index", "tip", true, Some("index.seg1"), [0.497583, 0.797612, 0.021662]),
    g("middle", "seg1", true, Some("arm.hand"), [0.449153, 0.797612, -0.003595]),
    g("middle", "seg2", true, Some("middle.seg1"), [0.479457, 0.797612, -0.003595]),
    g("middle", "seg3", true, Some("middle.seg1"), [0.496609, 0.797612, -0.003595]),
    g("middle", "tip", true, Some("middle.seg1"), [0.514758, 0.797612, -0.003595]),
    g("ring", "seg1", true, Some("arm.hand"), [0.443117, 0.797612, -0.025270]),
    g("ring", "seg2", true, Some("ring.seg1"), [0.470784, 0.797612, -0.026478]),
    g("ring", "seg3", true, Some("ring.seg1"), [0.486371, 0.797612, -0.027159]),
    g("ring", "tip", true, Some("ring.seg1"), [0.503119, 0.797612, -0.027890]),
    g("pinky", "seg1", true, Some("arm.hand"), [0.439533, 0.797612, -0.042884]),
    g("pinky", "seg2", true, Some("pinky.seg1"), [0.460053, 0.797612, -0.046687]),
    g("pinky", "seg3", true, Some("pinky.seg1"), [0.472854, 0.797612, -0.049060]),
    g("pinky", "tip", true, Some("pinky.seg1"), [0.486514, 0.797612, -0.051592]),
    g("leg", "thigh", true, None, [0.095930, 0.503488, 0.002907]),
    g("leg", "shin", true, Some("leg.thigh"), [0.095930, 0.261741, 0.015108]),
    g("leg", "foot", true, Some("leg.thigh"), [0.095930, 0.057049, -0.007689]),
    g("leg", "footToes", true, Some("leg.foot"), [0.095930, 0.015011, 0.067542]),
    g("leg", "footTip", true, Some("leg.foot"), [0.095930, 0.015011, 0.135565]),
    g("leg", "heel", true, Some("leg.foot"), [0.095930, 0.000086, -0.007689]),
    g("leg", "footTipPivot", true, Some("leg.foot"), [0.095930, 0.000086, 0.139837]),
    g("leg", "bankInner", true, Some("leg.foot"), [0.058198, 0.000086, 0.091921]),
    g("leg", "bankOuter", true, Some("leg.foot"), [0.133198, 0.000086, 0.091921]),
];

/// Where the Game and Unreal presets put the spine's second segment.
const GAME_SEG2: [f64; 3] = [0.000000, 0.642733, 0.000581];

/// Modules only the full Retarget Biped has (the face).
const FACE: [&str; 3] = ["jaw", "eyes", "eyeball"];

/// The spine's segments (`std.fkChain` Spine, `seg`), lowest and highest:
/// the retarget skeleton maps Vertebra 1..3 onto them (spec RB-04, RB-06).
pub const FIELDS: [(&str, u32, u32); 6] = [
    ("spine", 2, 3),
    ("neck", 1, 4),
    ("upperArmTwist", 0, 15),
    ("forearmTwist", 0, 15),
    ("thighTwist", 0, 15),
    ("shinTwist", 0, 15),
];

/// A new rig's options: the Biped's twist joints, `spine` segments.
fn options(spine: u32) -> BipedOptions {
    BipedOptions {
        spine,
        ..crate::acs3_biped::default_options()
    }
}

fn role(module: &str, side: Side, piece: &str) -> String {
    format!("{module}.{}.{piece}", side.token())
}

/// Every guide role with its parent role and template place (fractions),
/// parents first, each left guide followed by its right. `game`: the
/// Game/Unreal guides (no face, the spine's own second segment, no third
/// segment).
pub fn guides(o: &BipedOptions, game: bool) -> Vec<TemplateGuide> {
    let _ = o;
    let mut out = Vec::new();
    for d in &GUIDES {
        if game && (FACE.contains(&d.module) || (d.module == "spine" && d.piece == "seg3")) {
            continue;
        }
        let sides: &[Side] = if d.sided {
            &[Side::Left, Side::Right]
        } else {
            &[Side::Centre]
        };
        for &side in sides {
            let parent = d.parent.map(|p| {
                let (m, piece) = p.split_once('.').expect("module.piece");
                let parent_sided = GUIDES
                    .iter()
                    .any(|e| e.module == m && e.piece == piece && e.sided);
                role(m, if parent_sided { side } else { Side::Centre }, piece)
            });
            let mut at = if game && d.module == "spine" && d.piece == "seg2" {
                DVec3::from_array(GAME_SEG2)
            } else {
                DVec3::from_array(d.at)
            };
            if side == Side::Right {
                at.x = -at.x;
            }
            out.push((role(d.module, side, d.piece), parent, at));
        }
    }
    out
}

/// One module of the list.
fn module(
    name: &str,
    kind: &str,
    side: Side,
    plug: Option<(&str, &str)>,
    options: &[&str],
    tip: Option<String>,
) -> ModuleInstance {
    // A sided module plugs into the same side of a sided module.
    let plug_side = |module: &str| {
        if matches!(module, "shoulder" | "arm") {
            side
        } else {
            Side::Centre
        }
    };
    ModuleInstance {
        name: name.into(),
        kind: kind.into(),
        side,
        plug: plug.map(|(module, socket)| Plug {
            module: format!("{module}.{}", plug_side(module).token()),
            socket: socket.into(),
        }),
        owner: None,
        twin: (side != Side::Centre).then(|| format!("{name}.{}", side.other().token())),
        options: options.iter().map(|o| (*o).to_string()).collect(),
        count: 0,
        tip,
        controller: true,
    }
}

/// Segments of each finger (the preset's `std.fkChain` fingers).
const FINGER_SEGMENTS: u32 = 3;
const FINGERS: [&str; 5] = ["thumb", "index", "middle", "ring", "pinky"];

/// The Retarget Biped as a module list (spec RB-02), in build order;
/// `face`: with the Jaw, Eyes and Eyeballs (not in Game/Unreal).
pub fn module_list(face: bool) -> Vec<ModuleInstance> {
    let c = Side::Centre;
    let tip = |r: &str| Some(r.to_string());
    let mut out = vec![
        module("root", RETARGET_ROOT, c, None, &[], tip("spine.C.seg1")),
        module(
            "spine",
            FK_CHAIN,
            c,
            Some(("root", "hips")),
            &["spine"],
            tip("chest.C.main"),
        ),
        module(
            "chest",
            JOINT,
            c,
            Some(("spine", "end")),
            &[],
            tip("chest.C.tip"),
        ),
        module(
            "neck",
            FK_CHAIN,
            c,
            Some(("chest", "main")),
            &["neck"],
            tip("head.C.base"),
        ),
        module(
            "head",
            ADV_JOINT,
            c,
            Some(("neck", "end")),
            &[],
            tip("head.C.tip"),
        ),
    ];
    if face {
        out.push(module(
            "jaw",
            JOINT,
            c,
            Some(("head", "base")),
            &[],
            tip("jaw.C.tip"),
        ));
        out.push(ModuleInstance {
            controller: false,
            ..module("eyes", ADV_JOINT, c, Some(("head", "base")), &[], None)
        });
        for side in [Side::Left, Side::Right] {
            out.push(module(
                "eyeball",
                JOINT,
                side,
                Some(("head", "base")),
                &[],
                None,
            ));
        }
    }
    for side in [Side::Left, Side::Right] {
        let arm_guide = role("arm", side, "arm");
        out.push(module(
            "shoulder",
            JOINT,
            side,
            Some(("chest", "main")),
            &[],
            Some(arm_guide),
        ));
        let arm = module(
            "arm",
            ARM,
            side,
            Some(("shoulder", "main")),
            &["upperArmTwist", "forearmTwist"],
            None,
        );
        let owner = arm.id();
        out.push(arm);
        for finger in FINGERS {
            out.push(ModuleInstance {
                owner: Some(owner.clone()),
                count: FINGER_SEGMENTS,
                ..module(
                    finger,
                    FK_CHAIN,
                    side,
                    Some(("arm", "hand")),
                    &[],
                    Some(role(finger, side, "tip")),
                )
            });
        }
    }
    for side in [Side::Left, Side::Right] {
        out.push(module(
            "leg",
            BIPED_LEG,
            side,
            Some(("root", "hips")),
            &["thighTwist", "shinTwist"],
            None,
        ));
    }
    out.push(ModuleInstance {
        controller: false,
        ..module("retargeting", BIPED_RETARGET, c, None, &[], None)
    });
    out
}

/// The look of the FK controller of `module`'s `piece`: the Root, Chest
/// and Shoulders from spec RB-03/RB-05 (the preset's sizes halved for
/// reference size 2), the rest as the Biped's.
pub fn look(module: &str, piece: &str) -> Look {
    match (module, piece) {
        ("root", "hips") => circle(0.028),
        ("root", _) => cube(0.14, 0.005, 0.14, 0.),
        ("spine", _) => circle(0.09),
        ("chest", _) => cube(0.118, 0.0735, 0.044, 0.),
        ("shoulder", _) => circle(0.028),
        (m, p) => crate::acs3_biped::look(m, p),
    }
}

/// How Fit to Mesh embeds a guide: as the Biped's, with the Root,
/// Chest and the spine's segments centred front to back. PROVISIONAL
/// (ACSF-Q06).
pub fn embed_of(role: &str) -> Embed {
    match role.split('.').next().unwrap_or("") {
        "root" | "chest" => Embed::Depth,
        _ => crate::acs3_biped::embed_of(role),
    }
}
