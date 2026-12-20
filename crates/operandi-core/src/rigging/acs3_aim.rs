//! Aim targets on the Auto Rig (ACS3 port, leftovers batch 2): the head
//! and the eyes can look at a target, and each shoulder can aim at one.
//!
//! Adapted from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT licence: LICENSES/MIT-AutoCharacterSystem.txt
//! (also in NOTICE). From the Biped preset (`Presets/Rigs/Biped.lxp`) and
//! `modules/adv_joint.py`, `modules/aim_at_joint.py`, `modules/eyes.py`:
//!
//! - The Head and the EyesController are ACS3 Advanced Joints: an FK
//!   controller and a target mode. `Head_TargetMain (Ctrl)` (a plane in
//!   front), `Head_TargetBank (Ctrl)` (its Z turn rolls the aim) and
//!   `Head_AimUpVector (Ctrl)` (where the aim's up points). The panel's
//!   `Targeting` blends FK to target, stepped by `SteppedBlending`
//!   (`BlendedTargetingValue`: a Linear Blend from Targeting to its
//!   floor), `PinToTarget` slides the joint so its tip sits on the target
//!   (`BlendedAimAtJointPosition`), `TargetStretchAmount` stretches the
//!   joint to reach it (`RawAimAtVectorBlendedLength`).
//! - The eyeballs take the EyesController's turn (`eyes.py` links its
//!   socket's world rotation to the eyeball sockets); the eyes target sits
//!   twice the eyes' length ahead (`TargetRestDistanceFactor` 2).
//! - The shoulders are ACS3 Aim At Joints: `Shoulder_Target (Ctrl)` at
//!   the shoulder's tip, `Shoulder_UpVector (Ctrl)`, `Shoulder_Extra (Ctrl)`
//!   (bank), and the Shoulder panel's `PinToTarget` and
//!   `AutoStretchAmount`.
//!
//! How it is built here: on the FK controller a Distance constraint (the
//! pin: the controller keeps its joint's length from the target) and a
//! Direction constraint (the aim, with the up controller and the bank's
//! turn as roll, holding the rest turn as its offset), both weighted by
//! the panel; an Aim Stretch piece (`aimStretch`) on the joint scales it
//! along its bone towards the target.
//!
//! PROVISIONAL (ACSF-Q51..Q53 in docs/SPECIFICATION_QUESTIONS.md): ACS3's
//! shoulders always aim; here the Shoulder panel has a Targeting channel
//! too, starting at 0 (FK, as the shoulders were, so retargeting keeps
//! keying them); target distances and control sizes are ours; there's no
//! FK/target matching switch yet.
use crate::Result;
use crate::acs3_controllers::{Look, Shape, set_world};
use crate::character_rig::{CharacterRig, Part, Side, add_locator};
use crate::locator::LocatorKind;
use crate::rig::Piece;
use crate::rigging::acs3_links as links;
use crate::scene::Scene;
use glam::{DMat4, DQuat, DVec3};

/// The kind name of the Aim Stretch piece.
pub const KIND: &str = "aimStretch";

/// The Aim Stretch piece's channels after `enable`.
pub const CHANNELS: [&str; 5] = ["amount", "length", "axis.X", "axis.Y", "axis.Z"];

/// The wiring module name (acs3_links tags).
const MODULE: &str = "aim";

/// Panel channels (ACS3's names).
pub const TARGETING: &str = "Targeting";
pub const STEPPED: &str = "SteppedBlending";
pub const PIN: &str = "PinToTarget";
pub const TARGET_STRETCH: &str = "TargetStretchAmount";
pub const AUTO_STRETCH: &str = "AutoStretchAmount";

/// How far ahead the head's target sits, in head lengths (ours).
const HEAD_TARGET_LENGTHS: f64 = 3.;
/// How far ahead the eyes' target sits, in eye lengths (ACS3's
/// `TargetRestDistanceFactor` for the eyes).
const EYES_TARGET_LENGTHS: f64 = 2.;
/// How far above its base an up controller sits, in base lengths (ours).
const UP_LENGTHS: f64 = 1.5;

/// An Aim Stretch channel's default.
pub fn default_value(name: &str) -> Option<f64> {
    Some(match name {
        "amount" => 0.,
        "length" => 1.,
        "axis.X" | "axis.Y" => 0.,
        "axis.Z" => 1.,
        _ => return None,
    })
}

/// The Aim Stretch piece on world `w`: the item scales along its own
/// `axis` so a bone `length` long reaches the target's point, by Amount.
pub fn stretch(p: &Piece, w: DMat4, look: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let Some(&target) = p.targets.first() else {
        return w;
    };
    let (amount, length) = (p.num("amount"), p.num("length"));
    let axis = p.vec3("axis.").normalize_or_zero();
    if amount == 0. || length <= 1e-12 || axis == DVec3::ZERO {
        return w;
    }
    let reach = look(target).w_axis.truncate().distance(w.w_axis.truncate());
    let factor = 1. + amount * (reach / length - 1.);
    if !factor.is_finite() || factor <= 1e-6 {
        return w;
    }
    // Scale by `factor` along `axis` in the item's own space.
    let along = DMat4::from_cols(
        (DVec3::X + axis * (factor - 1.) * axis.x).extend(0.),
        (DVec3::Y + axis * (factor - 1.) * axis.y).extend(0.),
        (DVec3::Z + axis * (factor - 1.) * axis.z).extend(0.),
        glam::DVec4::W,
    );
    w * along
}

/// Whether `role` is one of the aim controllers made here.
pub fn is_role(role: &str) -> bool {
    let piece = role.rsplit('.').next().unwrap_or("");
    matches!(piece, "target" | "targetBank" | "aimUp") || role == EYES
}

/// The EyesController's FK controller.
pub const EYES: &str = "eyes.C.main";

/// How the aim controllers are drawn (ACS3's shapes; sizes ours).
pub fn look(role: &str) -> Option<Look> {
    let module = role.split('.').next().unwrap_or("");
    let piece = role.rsplit('.').next().unwrap_or("");
    let plane = |w: f64| Look {
        shape: Shape::Plane,
        size: DVec3::new(w, w, 0.),
        offset: DVec3::ZERO,
    };
    Some(match (module, piece) {
        ("eyes", "main") => Look {
            shape: Shape::Pyramid,
            size: DVec3::new(0.0375, 0.0375, 0.0375),
            offset: DVec3::ZERO,
        },
        ("eyes", "target") => Look {
            shape: Shape::Plane,
            size: DVec3::new(0.075, 0.03, 0.),
            offset: DVec3::ZERO,
        },
        (_, "target") => plane(0.04),
        (_, "aimUp") => plane(0.015),
        (_, "targetBank") => Look {
            shape: Shape::Circle,
            size: DVec3::splat(0.045),
            offset: DVec3::ZERO,
        },
        _ => return None,
    })
}

fn name(role: &str) -> String {
    let mut parts = role.split('.');
    let (module, side, piece) = (
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
        parts.next().unwrap_or(""),
    );
    let side = match side {
        "L" => "Left.",
        "R" => "Right.",
        _ => "",
    };
    let m = match module {
        "head" => "Head",
        "eyes" => "EyesController",
        _ => "Shoulder",
    };
    let p = match (module, piece) {
        ("eyes", "main") => "FKMain",
        ("shoulder", "target") => "Target",
        ("shoulder", "aimUp") => "UpVector",
        ("shoulder", "targetBank") => "Extra",
        (_, "target") => "TargetMain",
        (_, "targetBank") => "TargetBank",
        _ => "AimUpVector",
    };
    format!("{side}{m}_{p} (Ctrl)")
}

/// Makes or moves controller `role` under `parent` at world `m`.
fn place(scene: &mut Scene, rig: &CharacterRig, role: &str, parent: u64, m: DMat4) -> Result<u64> {
    let name = name(role);
    let id = match rig.controller(role).filter(|id| scene.item(*id).is_some()) {
        Some(id) => {
            if scene.item(id).and_then(|i| i.parent) != Some(parent) {
                scene.set_parent(id, Some(parent), true)?;
            }
            id
        }
        None => add_locator(
            scene,
            LocatorKind::Controller,
            &name,
            Some(parent),
            m.w_axis.truncate(),
        )?,
    };
    set_world(scene, id, m)?;
    if let Some(item) = scene.item_mut(id)
        && item.name != name
    {
        item.name = name;
    }
    Ok(id)
}

/// One aim set-up: its module and side, its FK controller and joint, the
/// joint's tip and where its target goes (in base-to-tip lengths).
struct Site {
    module: &'static str,
    side: Side,
    base: u64,
    joint: Option<u64>,
    from: DVec3,
    to: DVec3,
    lengths: f64,
    parent: u64,
}

/// `id`'s parent's world as the scene holds it (the rig at rest: Build
/// Skeleton measures rest offsets, whatever the pose).
fn rest_parent(scene: &Scene, id: u64) -> DMat4 {
    scene
        .item(id)
        .and_then(|i| i.parent)
        .and_then(|p| scene.world_matrix(p).ok())
        .unwrap_or(DMat4::IDENTITY)
}

fn rot(m: DMat4) -> DQuat {
    m.to_scale_rotation_translation().1.normalize()
}

/// The Targeting a site's pieces take: stepped for the head and the
/// eyes (ACS3's `BlendedTargetingValue`), plain for the shoulders.
fn targeting_expr(module: &str) -> &'static str {
    if module == "shoulder" {
        "t"
    } else {
        "t * (1 - s) + floor(t) * s"
    }
}

/// Makes the target, bank and up controllers of `site` and its pieces.
fn build_site(
    scene: &mut Scene,
    rig: &CharacterRig,
    tag: &str,
    site: &Site,
    up_dir: DVec3,
    made: &mut Vec<Part>,
) -> Result<()> {
    let tok = site.side.token();
    let role = |p: &str| format!("{}.{tok}.{p}", site.module);
    let Some(panel) = rig.controller(&role("panel")) else {
        return Ok(());
    };
    let bone = site.to - site.from;
    let length = bone.length();
    if length < 1e-9 {
        return Ok(());
    }
    let dir = bone / length;
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let base_q = rot(world(scene, site.base));
    let target_at = site.from + dir * (length * site.lengths);
    let up_at = site.from + up_dir * (length * UP_LENGTHS);
    let target = place(
        scene,
        rig,
        &role("target"),
        site.parent,
        DMat4::from_rotation_translation(base_q, target_at),
    )?;
    let bank = place(
        scene,
        rig,
        &role("targetBank"),
        target,
        DMat4::from_rotation_translation(base_q, target_at),
    )?;
    let up = place(
        scene,
        rig,
        &role("aimUp"),
        site.parent,
        DMat4::from_rotation_translation(base_q, up_at),
    )?;
    for (r, id) in [("target", target), ("targetBank", bank), ("aimUp", up)] {
        made.push(Part {
            role: role(r),
            item: id,
        });
    }
    let stepped = targeting_expr(site.module);
    let targeting = [("t", panel, TARGETING), ("s", panel, STEPPED)];
    // The pin: the controller keeps one bone length from the target.
    let pin = links::new_id(scene)?;
    let mut p = Piece::new(pin, "distance", site.base, vec![target]);
    p.set("distance", crate::rig::clean(length))?;
    p.set("influence", 0.)?;
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    let mut inputs = targeting.to_vec();
    inputs.push(("p", panel, PIN));
    links::expression(
        scene,
        tag,
        &inputs,
        &format!("({stepped}) * p"),
        (pin, "influence"),
    )?;
    // The aim: Z at the target, Y towards the up controller, the rest turn
    // as the offset, the bank's Z turn as roll.
    let aim = links::new_id(scene)?;
    let mut p = Piece::new(aim, "direction", site.base, vec![target]);
    p.refs.insert("upItem".into(), up);
    p.set("upAxis", -1.)?;
    p.set("influence", 0.)?;
    if let Some(basis) = crate::rig_eval::aim_rotation(target_at - site.from, up_at - site.from, &p)
    {
        let (x, y, z) = (basis.inverse() * base_q)
            .normalize()
            .to_euler(glam::EulerRot::XYZ);
        for (n, v) in [
            ("offset.rot.X", x),
            ("offset.rot.Y", y),
            ("offset.rot.Z", z),
        ] {
            p.set(n, crate::rig::clean(v))?;
        }
    }
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    links::expression(scene, tag, &targeting, stepped, (aim, "influence"))?;
    links::link(scene, tag, (bank, "rot.Z"), (aim, "roll"))?;
    // The stretch: the joint scales along its bone to reach the target.
    if let Some(joint) = site.joint {
        let axis = rot(world(scene, joint)).inverse() * dir;
        let id = links::new_id(scene)?;
        let mut p = Piece::new(id, KIND, joint, vec![target]);
        p.set("length", crate::rig::clean(length))?;
        for (n, v) in [("axis.X", axis.x), ("axis.Y", axis.y), ("axis.Z", axis.z)] {
            p.set(n, crate::rig::clean(v))?;
        }
        p.names.insert("acs3".into(), tag.into());
        scene.animation.rig.pieces.push(p);
        let channel = if site.module == "shoulder" {
            AUTO_STRETCH
        } else {
            TARGET_STRETCH
        };
        let mut inputs = targeting.to_vec();
        inputs.push(("k", panel, channel));
        links::expression(
            scene,
            tag,
            &inputs,
            &format!("({stepped}) * k"),
            (id, "amount"),
        )?;
    }
    Ok(())
}

/// The shoulder's arm follows the target when the shoulder stretches to
/// it (ACS3 plugs the arm into the stretched shoulder's tip): a Position
/// constraint on the arm's FK controller, weighted like the stretch.
fn arm_follows(
    scene: &mut Scene,
    rig: &CharacterRig,
    tag: &str,
    side: Side,
    panel: u64,
) -> Result<()> {
    let tok = side.token();
    let (Some(arm), Some(target)) = (
        rig.controller(&format!("arm.{tok}.arm")),
        rig.controller(&format!("shoulder.{tok}.target")),
    ) else {
        return Ok(());
    };
    let id = links::new_id(scene)?;
    let mut p = Piece::new(id, "position", arm, vec![target]);
    p.set("influence", 0.)?;
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    links::expression(
        scene,
        tag,
        &[("t", panel, TARGETING), ("k", panel, AUTO_STRETCH)],
        "t * k",
        (id, "influence"),
    )?;
    Ok(())
}

/// The EyesController: an FK controller on the head at the eyes, turned
/// to look along the eyes; each eyeball's space takes its turn by an
/// Orientation Space piece at full Influence.
fn eyes(
    scene: &mut Scene,
    rig: &CharacterRig,
    tag: &str,
    made: &mut Vec<Part>,
) -> Result<Option<Site>> {
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let (Some(head), Some(base)) = (rig.controller("head.C.base"), rig.joint("eyes.C.base")) else {
        return Ok(None);
    };
    let from = world(scene, base).w_axis.truncate();
    let head_q = rot(world(scene, head));
    let ahead = (head_q * DVec3::Z).normalize_or(DVec3::Z);
    // The eyes' length: from their base to the guide's tip (0.1 of the
    // template's height), as a fraction of the reference size.
    let length = 0.05 * rig.reference_size;
    let to = from + ahead * length;
    let id = place(
        scene,
        rig,
        EYES,
        head,
        DMat4::from_rotation_translation(head_q, from),
    )?;
    made.push(Part {
        role: EYES.into(),
        item: id,
    });
    isolate_eyes(scene, rig, tag, id)?;
    let me = rig.clone();
    for side in ["L", "R"] {
        let Some(ball) = me.controller(&format!("eyeball.{side}.main")) else {
            continue;
        };
        let space = rest_parent(scene, ball);
        let offset = head_q.inverse() * rot(space);
        let (x, y, z) = offset.to_euler(glam::EulerRot::XYZ);
        let pivot = scene
            .item(ball)
            .map_or(DVec3::ZERO, |i| i.transform.translation);
        let pid = links::new_id(scene)?;
        let mut p = Piece::new(pid, crate::rigging::acs3_isolate::KIND, ball, vec![id]);
        for (n, v) in [
            ("influence", 1.),
            ("offset.rot.X", x),
            ("offset.rot.Y", y),
            ("offset.rot.Z", z),
            ("offset.pos.X", pivot.x),
            ("offset.pos.Y", pivot.y),
            ("offset.pos.Z", pivot.z),
        ] {
            p.set(n, crate::rig::clean(v))?;
        }
        p.names.insert("acs3".into(), tag.into());
        scene.animation.rig.pieces.push(p);
    }
    Ok(Some(Site {
        module: "eyes",
        side: Side::Centre,
        base: id,
        joint: None,
        from,
        to,
        lengths: EYES_TARGET_LENGTHS,
        parent: head,
    }))
}

/// The EyesController's Isolate Orientation (acs3_isolate.rs; made here
/// because the controller is).
fn isolate_eyes(scene: &mut Scene, rig: &CharacterRig, tag: &str, eyes: u64) -> Result<()> {
    let Some(panel) = rig.controller("eyes.C.panel") else {
        return Ok(());
    };
    let root = crate::rigging::acs3_base::rig_space(scene, rig.root);
    let space = rest_parent(scene, eyes);
    let root_q = rot(scene.world_matrix(root).unwrap_or(DMat4::IDENTITY));
    let (x, y, z) = (root_q.inverse() * rot(space)).to_euler(glam::EulerRot::XYZ);
    let pivot = scene
        .item(eyes)
        .map_or(DVec3::ZERO, |i| i.transform.translation);
    let id = links::new_id(scene)?;
    let mut p = Piece::new(id, crate::rigging::acs3_isolate::KIND, eyes, vec![root]);
    for (n, v) in [
        ("influence", 0.),
        ("offset.rot.X", x),
        ("offset.rot.Y", y),
        ("offset.rot.Z", z),
        ("offset.pos.X", pivot.x),
        ("offset.pos.Y", pivot.y),
        ("offset.pos.Z", pivot.z),
    ] {
        p.set(n, crate::rig::clean(v))?;
    }
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    links::link(
        scene,
        tag,
        (panel, crate::rigging::acs3_isolate::CHANNEL),
        (id, "influence"),
    )?;
    Ok(())
}

/// Makes (or, rebuilding, moves) the aim set-ups of an ACS3 rig whose
/// controllers and panels are built, keeping ids and keys. Runs after the
/// panels (it reads their channels).
pub fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let tag = links::tag(MODULE, root);
    links::clear(scene, &tag);
    let world = |s: &Scene, id: u64| s.world_matrix(id).unwrap_or(DMat4::IDENTITY);
    let at = |s: &Scene, id: u64| world(s, id).w_axis.truncate();
    let up_dir = (rot(world(scene, root)) * DVec3::Y).normalize_or(DVec3::Y);
    let mut made: Vec<Part> = Vec::new();
    let mut sites: Vec<Site> = Vec::new();
    // The eyes first: the head's site reads none of it, but the eyeballs'
    // spaces must be measured before the head can turn.
    if let Some(s) = eyes(scene, &rig, &tag, &mut made)? {
        sites.push(s);
    }
    // The head's target follows the Base (ACS3's Head_RigSpace plug);
    // on a rig without one, the controller the head hangs from.
    let head_space = rig.controller(crate::rigging::acs3_base::ROLE).or_else(|| {
        rig.controller("head.C.base")
            .and_then(|h| scene.item(h).and_then(|i| i.parent))
    });
    if let (Some(base), Some(j), Some(tip), Some(parent)) = (
        rig.controller("head.C.base"),
        rig.joint("head.C.base"),
        rig.joint("head.C.tip"),
        head_space,
    ) {
        sites.push(Site {
            module: "head",
            side: Side::Centre,
            base,
            joint: Some(j),
            from: at(scene, j),
            to: at(scene, tip),
            lengths: HEAD_TARGET_LENGTHS,
            parent,
        });
    }
    for side in [Side::Left, Side::Right] {
        let tok = side.token();
        if let (Some(base), Some(j), Some(tip), Some(parent)) = (
            rig.controller(&format!("shoulder.{tok}.base")),
            rig.joint(&format!("shoulder.{tok}.base")),
            rig.joint(&format!("shoulder.{tok}.tip")),
            rig.controller(&format!("shoulder.{tok}.base"))
                .and_then(|h| scene.item(h).and_then(|i| i.parent)),
        ) {
            sites.push(Site {
                module: "shoulder",
                side,
                base,
                joint: Some(j),
                from: at(scene, j),
                to: at(scene, tip),
                lengths: 1.,
                parent,
            });
        }
    }
    // The new controllers must be on the rig before the sites read it.
    let mut rig = rig;
    for site in &sites {
        build_site(scene, &rig, &tag, site, up_dir, &mut made)?;
        rig.controllers
            .retain(|p| !made.iter().any(|m| m.role == p.role));
        rig.controllers.extend(made.iter().cloned());
    }
    for side in [Side::Left, Side::Right] {
        if let Some(panel) = rig.controller(&format!("shoulder.{}.panel", side.token())) {
            arm_follows(scene, &rig, &tag, side, panel)?;
        }
    }
    let stale: Vec<u64> = rig
        .controllers
        .iter()
        .filter(|p| is_role(&p.role) && !made.iter().any(|new| new.role == p.role))
        .map(|p| p.item)
        .filter(|id| scene.item(*id).is_some())
        .collect();
    if !stale.is_empty() {
        scene.delete_items(&stale, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
    }
    let c = scene.character_rig_mut(root).expect("checked");
    c.controllers.retain(|p| !is_role(&p.role));
    c.controllers.extend(made);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aim_stretch_scales_along_the_axis_to_reach_the_target() {
        let mut p = Piece::new(1, KIND, 2, vec![3]);
        p.set("length", 1.).unwrap();
        p.set("amount", 1.).unwrap();
        let look = |_: u64| DMat4::from_translation(DVec3::Z * 2.);
        let w = stretch(&p, DMat4::IDENTITY, &look);
        assert!((w.transform_vector3(DVec3::Z) - DVec3::Z * 2.).length() < 1e-12);
        assert!((w.transform_vector3(DVec3::X) - DVec3::X).length() < 1e-12);
        p.set("amount", 0.5).unwrap();
        let w = stretch(&p, DMat4::IDENTITY, &look);
        assert!((w.transform_vector3(DVec3::Z).z - 1.5).abs() < 1e-12);
    }
}
