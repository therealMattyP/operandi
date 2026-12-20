//! The Retarget Biped's Retargeting module (ACS3 `std.bipedRetarget`,
//! spec RB-06): a retarget skeleton (motion capture or other animation
//! goes on it), which, once attached, turns the rig's controllers from
//! underneath, so animators can still layer their own keys on top.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From `Presets/Rigs/Retarget_Biped.lxp` and
//! `Scripts/modules/retarget.py`:
//!
//! - The skeleton: `Retargeting_Root (Ctrl)` > `Vertebra_1..4` >
//!   `Neck_1` > `Head_1`; `Shoulder_Base` > `Arm` > `Forearm` > `Hand` >
//!   finger joints 1..3 per finger; `Thigh` > `Shin` > `Foot` >
//!   `FootToes` from the Root; shown in Animate. Each sits where the
//!   controller it maps to rests (`SKELETON_MAP`).
//! - Attach To Rig adds a `RetargetRotation` transform before each mapped
//!   controller's own rotation (and `RetargetPosition` on the Root),
//!   equal to its retarget joint's local turn; Detach removes them.
//! - `Retargeting_Panel (Ctrl)`: `Blending` times one weight per body
//!   part is how much of the retarget joint's turn each controller takes.
//!
//! How it is built here: the transforms are a Retarget Drive piece
//! (`retargetDrive`) on each controller. It turns the controller by its
//! retarget joint's turn away from rest (rest measured when attached),
//! before the controller's own turn, by its Influence, which a link sets
//! to Blending x the part's weight.
//!
//! PROVISIONAL (ACSF-Q63 in docs/SPECIFICATION_QUESTIONS.md): the
//! skeleton hangs from the Base; with a two-segment spine Vertebra 3 is
//! left out and Vertebra 4 hangs from Vertebra 2 (ACS3's Set 3 Joints
//! Spine).
use crate::Result;
use crate::acs3_controllers::{Look, Shape, set_world};
use crate::character_rig::{CharacterRig, Part, Side, add_locator};
use crate::locator::LocatorKind;
use crate::rig::Piece;
use crate::rigging::acs3_links as links;
use crate::rigging::acs3_modules::BIPED_RETARGET;
use crate::scene::Scene;
use glam::{DMat4, DQuat, DVec3};

/// The Retarget Drive piece's kind name.
pub const KIND: &str = "retargetDrive";

/// The panel's master weight (ACS3's name).
pub const BLENDING: &str = "Blending";

/// The Retarget Drive piece's channels after `enable`: its Influence,
/// whether it moves (the Root's position) rather than turns, and the
/// rest it measures from (the controller's own rest turn and its retarget
/// joint's rest turn and place, in their parents).
pub const CHANNELS: [&str; 13] = [
    "influence",
    "position",
    "restCtrl.X",
    "restCtrl.Y",
    "restCtrl.Z",
    "restCtrl.W",
    "restSource.X",
    "restSource.Y",
    "restSource.Z",
    "restSource.W",
    "restSource.pos.X",
    "restSource.pos.Y",
    "restSource.pos.Z",
];

/// A Retarget Drive channel's default.
pub fn default_value(name: &str) -> Option<f64> {
    Some(match name {
        "restCtrl.W" | "restSource.W" => 1.,
        n if CHANNELS.contains(&n) => 0.,
        _ => return None,
    })
}

/// The panel's weight for the Root's move.
pub const BODY_TRANSLATION: &str = "BodyTranslation";

/// The Retargeting panel's part weights and their labels, in ACS3's
/// order (Blending comes first).
const PANEL_PARTS: [(&str, &str); 17] = [
    ("BodyTranslation", "Body Translation"),
    ("Torso", "Torso"),
    ("HeadandNeck", "Head and Neck"),
    ("RightShoulder", "Right Shoulder"),
    ("RightArm", "Right Arm"),
    ("RightHand", "Right Hand"),
    ("RightThumb", "Right Thumb"),
    ("RightFingers", "Right Fingers"),
    ("RightLeg", "Right Leg"),
    ("RightFoot", "Right Foot"),
    ("LeftShoulder", "Left Shoulder"),
    ("LeftArm", "Left Arm"),
    ("LeftHand", "Left Hand"),
    ("LeftThumb", "Left Thumb"),
    ("LeftFingers", "Left Fingers"),
    ("LeftLeg", "Left Leg"),
    ("LeftFoot", "Left Foot"),
];

/// The Retargeting panel's channels: Blending, then each part's weight,
/// all percent, all starting at 100% (ACS3's).
pub fn panel_channels() -> Vec<links::Channel> {
    std::iter::once(links::percent(BLENDING, "Blending", 1.))
        .chain(PANEL_PARTS.iter().map(|(n, l)| links::percent(n, l, 1.)))
        .collect()
}

/// The module name of the skeleton's roles (`retargeting.C.vertebra1`).
const MODULE: &str = "retargeting";

/// The panel's role.
pub const PANEL: &str = "retargeting.C.panel";

/// The tag on attached pieces and their links.
fn attach_tag(root: u64) -> String {
    links::tag("retarget-attach", root)
}

/// Whether `role` is one of the retarget skeleton's joints.
pub fn is_role(role: &str) -> bool {
    role.starts_with("retargeting.") && role != PANEL
}

/// How a retarget joint is drawn: rings, the head a pyramid (ACS3's
/// `isShape`; sizes ours).
pub fn look(role: &str) -> Option<Look> {
    if !is_role(role) {
        return None;
    }
    Some(if role.ends_with(".head1") {
        Look {
            shape: Shape::Pyramid,
            size: DVec3::new(0.01, 0.01, 0.05),
            offset: DVec3::ZERO,
        }
    } else {
        Look {
            shape: Shape::Circle,
            size: DVec3::splat(0.02),
            offset: DVec3::ZERO,
        }
    })
}

/// One joint of the retarget skeleton.
#[derive(Clone, Debug, PartialEq)]
pub struct Bone {
    pub role: String,
    /// ACS3's item name.
    pub name: String,
    pub parent: Option<String>,
    /// The controller it drives (`SKELETON_MAP`).
    pub drives: String,
    /// Its panel weight.
    pub part: String,
}

fn side_word(side: Side) -> &'static str {
    match side {
        Side::Left => "Left",
        Side::Right => "Right",
        Side::Centre => "",
    }
}

/// One retarget joint to add: its role piece, ACS3 name, parent role,
/// the controller it drives and its panel weight.
struct Add {
    piece: String,
    acs: String,
    parent: Option<String>,
    drives: String,
    part: String,
}

/// Adds bone `b` on `side` to `out`; returns its role.
fn push(out: &mut Vec<Bone>, side: Side, b: Add) -> String {
    let prefix = match side {
        Side::Centre => String::new(),
        s => format!("{}.", side_word(s)),
    };
    let role = format!("{MODULE}.{}.{}", side.token(), b.piece);
    out.push(Bone {
        role: role.clone(),
        name: format!("{prefix}Retargeting_{} (Ctrl)", b.acs),
        parent: b.parent,
        drives: b.drives,
        part: b.part,
    });
    role
}

/// The skeleton for a spine of `spine` segments, parents first.
pub fn bones(spine: u32) -> Vec<Bone> {
    let c = Side::Centre;
    let mut out = Vec::new();
    let centre = |piece: &str, acs: &str, parent, drives: &str, part: &str| Add {
        piece: piece.into(),
        acs: acs.into(),
        parent,
        drives: drives.into(),
        part: part.into(),
    };
    let root = push(
        &mut out,
        c,
        centre("root", "Root", None, "root.C.main", "Torso"),
    );
    let mut last = root.clone();
    for i in 1..=spine.min(3) {
        let (piece, acs) = (format!("vertebra{i}"), format!("Vertebra_{i}"));
        let drives = format!("spine.C.seg{i}");
        last = push(
            &mut out,
            c,
            centre(&piece, &acs, Some(last), &drives, "Torso"),
        );
    }
    let chest = push(
        &mut out,
        c,
        centre(
            "vertebra4",
            "Vertebra_4",
            Some(last),
            "chest.C.main",
            "Torso",
        ),
    );
    let neck = push(
        &mut out,
        c,
        centre(
            "neck1",
            "Neck_1",
            Some(chest.clone()),
            "neck.C.seg1",
            "HeadandNeck",
        ),
    );
    push(
        &mut out,
        c,
        centre("head1", "Head_1", Some(neck), "head.C.base", "HeadandNeck"),
    );
    for side in [Side::Left, Side::Right] {
        side_bones(&mut out, side, &root, &chest);
    }
    out
}

/// One side's arm, fingers and leg.
fn side_bones(out: &mut Vec<Bone>, side: Side, root: &str, chest: &str) {
    let s = side.token();
    let part = |p: &str| format!("{}{p}", side_word(side));
    let add = |piece: &str, acs: &str, parent: &str, drives: String, weight: &str| Add {
        piece: piece.into(),
        acs: acs.into(),
        parent: Some(parent.to_string()),
        drives,
        part: part(weight),
    };
    let shoulder = push(
        out,
        side,
        add(
            "shoulderBase",
            "Shoulder_Base",
            chest,
            format!("shoulder.{s}.main"),
            "Shoulder",
        ),
    );
    let arm = push(
        out,
        side,
        add("arm", "Arm", &shoulder, format!("arm.{s}.arm"), "Arm"),
    );
    let fore = push(
        out,
        side,
        add(
            "forearm",
            "Forearm",
            &arm,
            format!("arm.{s}.forearm"),
            "Arm",
        ),
    );
    let hand = push(
        out,
        side,
        add("hand", "Hand", &fore, format!("arm.{s}.hand"), "Hand"),
    );
    for finger in crate::rigging::acs3_panels::FINGERS {
        let title = format!("{}{}", finger[..1].to_ascii_uppercase(), &finger[1..]);
        let weight = if finger == "thumb" {
            "Thumb"
        } else {
            "Fingers"
        };
        let mut up = hand.clone();
        for i in 1..=3 {
            let (piece, acs) = (format!("{finger}{i}"), format!("{title}_{i}"));
            up = push(
                out,
                side,
                add(&piece, &acs, &up, format!("{finger}.{s}.seg{i}"), weight),
            );
        }
    }
    let thigh = push(
        out,
        side,
        add("thigh", "Thigh", root, format!("leg.{s}.thigh"), "Leg"),
    );
    let shin = push(
        out,
        side,
        add("shin", "Shin", &thigh, format!("leg.{s}.shin"), "Leg"),
    );
    let foot = push(
        out,
        side,
        add("foot", "Foot", &shin, format!("leg.{s}.foot"), "Foot"),
    );
    push(
        out,
        side,
        add(
            "footToes",
            "FootToes",
            &foot,
            format!("leg.{s}.footToes"),
            "Foot",
        ),
    );
}

/// Whether rig `root` has its retarget skeleton attached.
pub fn is_attached(scene: &Scene, root: u64) -> bool {
    let tag = attach_tag(root);
    scene
        .animation
        .rig
        .pieces
        .iter()
        .any(|p| p.kind == KIND && p.names.get("acs3") == Some(&tag))
}

/// Makes (or, rebuilding, moves onto the controllers' rest places) the
/// retarget skeleton of a rig with a Retargeting module whose controllers
/// are built. An attached skeleton is attached again from the new rest.
pub fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    if rig.modules_of_kind(BIPED_RETARGET).is_empty() || rig.controllers_group.is_none() {
        return Ok(());
    }
    let attached = is_attached(scene, root);
    links::clear(scene, &attach_tag(root));
    let base = crate::rigging::acs3_base::rig_space(scene, root);
    let mut made: Vec<Part> = Vec::new();
    for b in bones(rig.options.spine) {
        let Some(ctrl) = rig.controller(&b.drives) else {
            continue;
        };
        let parent = match &b.parent {
            Some(p) => made.iter().find(|m| &m.role == p).map(|m| m.item),
            None => Some(base),
        };
        let (_, q, t) = scene.world_matrix(ctrl)?.to_scale_rotation_translation();
        let world = DMat4::from_rotation_translation(q, t);
        let id = place(scene, &rig, &b, parent, world)?;
        made.push(Part {
            role: b.role,
            item: id,
        });
    }
    // Joints a smaller spine no longer has.
    let stale: Vec<u64> = rig
        .controllers
        .iter()
        .filter(|p| is_role(&p.role) && !made.iter().any(|m| m.role == p.role))
        .map(|p| p.item)
        .filter(|id| scene.item(*id).is_some())
        .collect();
    if !stale.is_empty() {
        scene.delete_items(&stale, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
    }
    let c = scene.character_rig_mut(root).expect("checked");
    c.controllers.retain(|p| !is_role(&p.role));
    c.controllers.extend(made);
    if attached {
        attach(scene, root)?;
    }
    Ok(())
}

/// Makes or moves retarget joint `b`.
fn place(
    scene: &mut Scene,
    rig: &CharacterRig,
    b: &Bone,
    parent: Option<u64>,
    world: DMat4,
) -> Result<u64> {
    let id = match rig
        .controller(&b.role)
        .filter(|id| scene.item(*id).is_some())
    {
        Some(id) => {
            if scene.item(id).and_then(|i| i.parent) != parent {
                scene.set_parent(id, parent, true)?;
            }
            id
        }
        None => add_locator(
            scene,
            LocatorKind::Controller,
            &b.name,
            parent,
            world.w_axis.truncate(),
        )?,
    };
    set_world(scene, id, world)?;
    Ok(id)
}

fn quat_of(m: DMat4) -> DQuat {
    m.to_scale_rotation_translation().1.normalize()
}

/// Attach To Rig: a Retarget Drive on every mapped controller (two on
/// the Root: its turn and its place), each linked to the panel's
/// Blending x its part. Measures rest from the scene as it is (call in
/// Setup). Returns how many controllers it drives.
pub fn attach(scene: &mut Scene, root: u64) -> Result<usize> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let tag = attach_tag(root);
    links::clear(scene, &tag);
    let panel = rig.controller(PANEL);
    let mut count = 0;
    for b in bones(rig.options.spine) {
        let (Some(src), Some(ctrl)) = (rig.controller(&b.role), rig.controller(&b.drives)) else {
            continue;
        };
        let Some(src_item) = scene.item(src) else {
            continue;
        };
        let src_parent = src_item.parent;
        let src_local = scene.local_matrix(src_item);
        let Some(ctrl_item) = scene.item(ctrl) else {
            continue;
        };
        let ctrl_rest = quat_of(scene.local_matrix(ctrl_item));
        let mut parts = vec![(false, b.part.clone())];
        if b.parent.is_none() {
            parts.push((true, BODY_TRANSLATION.to_string()));
        }
        for (position, part) in parts {
            let id = links::new_id(scene)?;
            let targets = std::iter::once(src).chain(src_parent).collect();
            let mut p = Piece::new(id, KIND, ctrl, targets);
            set_rest(&mut p, position, ctrl_rest, src_local)?;
            p.names.insert("acs3".into(), tag.clone());
            scene.animation.rig.pieces.push(p);
            if let Some(panel) = panel {
                links::expression(
                    scene,
                    &tag,
                    &[("b", panel, BLENDING), ("w", panel, part.as_str())],
                    "b * w",
                    (id, "influence"),
                )?;
            }
        }
        count += 1;
    }
    Ok(count)
}

/// Writes the rest a Retarget Drive measures from.
fn set_rest(p: &mut Piece, position: bool, ctrl: DQuat, src: DMat4) -> Result<()> {
    let (_, sq, st) = src.to_scale_rotation_translation();
    let sq = sq.normalize();
    let clean = crate::rig::clean;
    p.set("position", if position { 1. } else { 0. })?;
    for (name, v) in [
        ("restCtrl.X", ctrl.x),
        ("restCtrl.Y", ctrl.y),
        ("restCtrl.Z", ctrl.z),
        ("restCtrl.W", ctrl.w),
        ("restSource.X", sq.x),
        ("restSource.Y", sq.y),
        ("restSource.Z", sq.z),
        ("restSource.W", sq.w),
        ("restSource.pos.X", st.x),
        ("restSource.pos.Y", st.y),
        ("restSource.pos.Z", st.z),
    ] {
        p.set(name, clean(v))?;
    }
    Ok(())
}

/// Detach From Rig: removes every Retarget Drive and its links. Returns
/// whether there were any.
pub fn detach(scene: &mut Scene, root: u64) -> bool {
    let had = is_attached(scene, root);
    links::clear(scene, &attach_tag(root));
    had
}

/// `local` (a controller's own transform in its parent) with its Retarget
/// Drives applied: each turns it by its retarget joint's turn away from
/// rest, before its own turn, or (the Root's position drive) moves it by
/// the joint's move; `look` gives a target's world.
pub fn apply(scene: &Scene, item: u64, local: DMat4, look: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let mut local = local;
    for p in scene
        .animation
        .rig
        .on(item)
        .filter(|p| p.kind == KIND && p.flag("enable") && !p.is_missing())
    {
        let Some(&src) = p.targets.first() else {
            continue;
        };
        let parent = p.targets.get(1).map_or(DMat4::IDENTITY, |&t| look(t));
        let now = parent.inverse() * look(src);
        let amount = p.num("influence").clamp(0., 1.);
        let (s, q, t) = local.to_scale_rotation_translation();
        if p.flag("position") {
            let moved = now.w_axis.truncate() - p.vec3("restSource.pos.");
            local = DMat4::from_scale_rotation_translation(s, q, t + moved * amount);
        } else {
            let quat = |g: &str| {
                DQuat::from_xyzw(
                    p.num(&format!("{g}X")),
                    p.num(&format!("{g}Y")),
                    p.num(&format!("{g}Z")),
                    p.num(&format!("{g}W")),
                )
                .normalize()
            };
            let (rest_ctrl, rest_src) = (quat("restCtrl."), quat("restSource."));
            let turn = rest_src.inverse() * quat_of(now);
            let turn = DQuat::IDENTITY.slerp(rest_ctrl * turn * rest_ctrl.inverse(), amount);
            local = DMat4::from_scale_rotation_translation(s, (turn * q).normalize(), t);
        }
    }
    local
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_skeleton_maps_every_part() {
        let three = bones(3);
        // Root, Vertebra 1-4, Neck, Head, and 23 a side.
        assert_eq!(three.len(), 7 + 2 * 23);
        let two = bones(2);
        assert_eq!(two.len(), three.len() - 1);
        let v4 = two
            .iter()
            .find(|b| b.role == "retargeting.C.vertebra4")
            .unwrap();
        assert_eq!(v4.parent.as_deref(), Some("retargeting.C.vertebra2"));
        let pinky = three
            .iter()
            .find(|b| b.role == "retargeting.R.pinky3")
            .unwrap();
        assert_eq!(pinky.name, "Right.Retargeting_Pinky_3 (Ctrl)");
        assert_eq!(
            (pinky.drives.as_str(), pinky.part.as_str()),
            ("pinky.R.seg3", "RightFingers")
        );
    }
}
