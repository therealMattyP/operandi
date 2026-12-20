//! ACS3's std.muscleJoint (Joint Muscle.lxp and Biped_Adv.lxp, 6805cdf6).
//! Adapted from Auto Character System 3 by Lukasz Pazera, Copyright (c)
//! 2024 Lukasz Pazera, MIT (LICENSES/MIT-AutoCharacterSystem.txt).
//!
//! The native capsule muscle pushes nearby mesh points. These joints
//! instead deform through the skin, and use Operandi's rig constraints.

use super::acs3_modules::{Joints, ModuleInstance, Plug};
use super::{acs3_links as links, acs3_panels};
use crate::acs3_controllers::{Look, Shape};
use crate::character_rig::{CharacterRig, Part, Side, build_skeleton};
use crate::character_rig_commands::{flag, setup_step, target_rig, text};
use crate::rig::{Piece, UserType};
use crate::{Command, Editor, Result, Scene};
use glam::{DMat4, DVec3};

pub const KIND: &str = "std.muscleJoint";
const KEEP_X: &str = "KeepVolumeX";
const KEEP_Y: &str = "KeepVolumeY";
const MIN: &str = "MinimumStretch";
const MAX: &str = "MaximumStretch";
// The saved setup bounds in Joint Muscle.lxp.
const MINIMUM: f64 = 0.3;
const MAXIMUM: f64 = 3.;
const MIN_LENGTH: f64 = 1e-9;
const ENDPOINT_SIZE: f64 = 0.015;
const RING_SIZE: f64 = 0.025;

const CONTROLS: [(&str, &str); 4] = [
    ("headControl", "Head"),
    ("tailControl", "Tail"),
    ("extra", "Extra"),
    ("panel", "Panel"),
];

pub(crate) fn instance(name: &str, side: Side) -> ModuleInstance {
    ModuleInstance {
        name: name.into(),
        kind: KIND.into(),
        side,
        plug: Some(Plug {
            module: "spine.C".into(),
            socket: "chest".into(),
        }),
        owner: None,
        twin: Some(format!("{name}.{}", side.other().token())),
        options: vec![],
        count: 0,
        tip: Some(format!("{name}.{}.tail", side.token())),
        controller: true,
    }
}

pub(crate) fn joints(j: &mut Joints, m: &ModuleInstance, parent: Option<&str>) -> Result<()> {
    let head = m.role("head");
    j.push(head.clone(), parent, (j.at)(&head)?, m.tip.is_none());
    if let Some(tail) = &m.tip {
        j.push(m.role("tail"), Some(&head), (j.at)(tail)?, true);
    }
    Ok(())
}

pub(crate) fn look(piece: &str) -> Look {
    let (shape, size) = if matches!(piece, "headControl" | "tailControl") {
        (Shape::Box, ENDPOINT_SIZE)
    } else {
        (Shape::Circle, RING_SIZE)
    };
    Look {
        shape,
        size: DVec3::splat(size),
        offset: DVec3::ZERO,
    }
}

pub(crate) fn control_look(rig: &CharacterRig, role: &str) -> Option<Look> {
    rig.modules_of_kind(KIND).iter().find_map(|m| {
        CONTROLS
            .iter()
            .find_map(|&(piece, _)| (m.role(piece) == role).then(|| look(piece)))
    })
}

/// A muscle tip marks the span without adding a skin influence. The
/// head is weightable only when its deformation piece is installed.
pub(crate) fn non_deforming(rig: &CharacterRig) -> Vec<u64> {
    rig.modules_of_kind(KIND)
        .iter()
        .filter_map(|m| {
            let piece = if m.tip.is_some() { "tail" } else { "head" };
            rig.joint(&m.role(piece))
        })
        .collect()
}

pub(crate) fn owns_panel(rig: &CharacterRig, role: &str) -> bool {
    role.ends_with(".panel")
        && rig
            .modules_of_kind(KIND)
            .iter()
            .any(|m| m.role("panel") == role)
}

pub(crate) fn is_control(role: &str) -> bool {
    matches!(
        role.rsplit('.').next(),
        Some("headControl" | "tailControl" | "extra")
    )
}

pub(crate) const CONSTRAINT: &str = "muscleSpan";
pub(crate) const CHANNELS: [(&str, f64); 10] = [
    ("rest", 1.),
    ("center", 0.),
    ("axis", 2.),
    ("roll", 0.),
    ("acrossX", 1.),
    ("acrossY", 1.),
    (KEEP_X, 0.),
    (KEEP_Y, 0.),
    (MIN, MINIMUM),
    (MAX, MAXIMUM),
];
pub(crate) fn default_value(name: &str) -> Option<f64> {
    CHANNELS.iter().find_map(|&(n, v)| (n == name).then_some(v))
}

pub(crate) fn constrain(p: &Piece, world: DMat4, get: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let [head, tail] = p.targets.as_slice() else {
        return world;
    };
    let head = get(*head);
    let tail = get(*tail).w_axis.truncate();
    let delta = tail - head.w_axis.truncate();
    let rest = (p.num("rest") * head.z_axis.truncate().length()).max(MIN_LENGTH);
    let min = p.num(MIN).max(0.) * rest;
    let max = p.num(MAX).max(0.) * rest;
    let length = delta.length().max(min).min(max).max(MIN_LENGTH);
    let dir = delta.normalize_or(head.z_axis.truncate().normalize_or(DVec3::Z));
    let Some(aim) = crate::rig_eval::aim_rotation(dir, head.y_axis.truncate(), p) else {
        return world;
    };
    if p.flag("center") {
        let (s, q, _) = world.to_scale_rotation_translation();
        let (_, parent_q, _) = head.to_scale_rotation_translation();
        return DMat4::from_scale_rotation_translation(
            s,
            aim * parent_q.inverse() * q,
            tail - dir * (length * 0.5),
        );
    }
    let stretch = length / rest;
    let volume = stretch.sqrt().recip();
    let thickness = |channel: &str| 1. + (volume - 1.) * p.num(channel).clamp(0., 1.);
    let scale = DVec3::new(
        p.num("acrossX") * thickness(KEEP_X),
        p.num("acrossY") * thickness(KEEP_Y),
        stretch,
    ) * head.to_scale_rotation_translation().0;
    DMat4::from_scale_rotation_translation(scale, aim, tail - dir * length)
}

fn span(
    scene: &mut Scene,
    tag: &str,
    item: u64,
    ends: [u64; 2],
    rest: f64,
    center: bool,
) -> Result<u64> {
    let id = links::new_id(scene)?;
    let mut p = Piece::new(id, CONSTRAINT, item, ends.to_vec());
    p.set("rest", rest)?;
    p.set("center", f64::from(center))?;
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    Ok(id)
}

fn attach_tail(scene: &mut Scene, tag: &str, joint: u64, tail: u64) -> Result<()> {
    let id = links::new_id(scene)?;
    let mut p = Piece::new(id, "transform", joint, vec![tail]);
    p.set_offset_matrix(scene.world_matrix(tail)?.inverse() * scene.world_matrix(joint)?);
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    Ok(())
}

fn wire_panel(scene: &mut Scene, tag: &str, panel: u64, outputs: [u64; 2]) -> Result<()> {
    for c in [
        links::percent(KEEP_X, "Keep Volume X", 0.),
        links::percent(KEEP_Y, "Keep Volume Y", 0.),
        links::percent(MIN, "Minimum Stretch", MINIMUM),
        links::Channel {
            name: MAX,
            display: "Maximum Stretch",
            ty: UserType::Percentage,
            default: MAXIMUM,
            min: Some(0.),
            max: None,
        },
    ] {
        links::ensure_channel(scene, panel, c);
        for item in outputs {
            links::link(scene, tag, (panel, c.name), (item, c.name))?;
        }
    }
    Ok(())
}

pub(crate) fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let tag = links::tag(KIND, root);
    links::clear(scene, &tag);
    let mut made = Vec::new();
    for m in rig.modules_of_kind(KIND) {
        build_module(scene, &rig, &m, &tag, &mut made)?;
    }
    let c = scene.character_rig_mut(root).expect("checked");
    c.controllers
        .retain(|p| !made.iter().any(|new| new.role == p.role));
    c.controllers.extend(made);
    Ok(())
}

fn build_module(
    scene: &mut Scene,
    rig: &CharacterRig,
    m: &ModuleInstance,
    tag: &str,
    made: &mut Vec<Part>,
) -> Result<()> {
    let joint = rig
        .joint(&m.role("head"))
        .ok_or("Missing muscle head joint")?;
    let head_g = rig
        .guide(&m.role("head"))
        .ok_or("Missing muscle head guide")?;
    let tail_g = rig
        .guide(&m.role("tail"))
        .ok_or("Missing muscle tail guide")?;
    let parent = scene
        .item(joint)
        .and_then(|i| i.parent)
        .or(rig.controllers_group)
        .ok_or("Missing muscle parent")?;
    let tail_parent = rig
        .joint(&format!("arm.{}.arm", m.side.token()))
        .unwrap_or(parent);
    let head_w = scene.world_matrix(head_g)?;
    let tail_w = scene.world_matrix(tail_g)?;
    let head_at = head_w.w_axis.truncate();
    let tail_at = tail_w.w_axis.truncate();
    let delta = tail_at - head_at;
    let aim = Piece::new(0, CONSTRAINT, joint, vec![]);
    let (_, guide_rotation, _) = head_w.to_scale_rotation_translation();
    let up = head_w.y_axis.truncate();
    let q = crate::rig_eval::aim_rotation(delta, up, &aim).unwrap_or(guide_rotation);
    let pose = |at| DMat4::from_rotation_translation(q, at);
    crate::acs3_controllers::set_world(scene, joint, pose(head_at))?;
    let tip = rig.joint(&m.role("tail"));
    if let Some(tip) = tip {
        crate::acs3_controllers::set_world(scene, tip, pose(tail_at))?;
    }
    let panel_at = head_at + q * DVec3::Y * (RING_SIZE * rig.reference_size * 2.);
    let mut controls = [0; CONTROLS.len()];
    for (id_slot, ((piece, label), (parent, at))) in
        controls.iter_mut().zip(CONTROLS.into_iter().zip([
            (parent, head_at),
            (tail_parent, tail_at),
            (parent, head_at.lerp(tail_at, 0.5)),
            (parent, panel_at),
        ]))
    {
        let role = m.role(piece);
        let name = format!("{} (Ctrl)", crate::acs3_biped::base_name(&m.role(label)));
        let id = acs3_panels::place(scene, rig, &role, &name, parent, pose(at))?;
        made.push(Part { role, item: id });
        *id_slot = id;
    }
    let [head, tail, extra, panel] = controls;
    let rest = delta.length().max(MIN_LENGTH);
    let joint_pose = span(scene, tag, joint, [head, tail], rest, false)?;
    let extra_pose = span(scene, tag, extra, [head, tail], rest, true)?;
    wire_panel(scene, tag, panel, [joint_pose, extra_pose])?;
    for (from, to) in [
        ("rot.Z", "roll"),
        ("scl.X", "acrossX"),
        ("scl.Y", "acrossY"),
    ] {
        // Rest orientation belongs to the parent frame, not to the roll channel.
        if from == "rot.Z" {
            let rest_roll = scene
                .item(extra)
                .ok_or("Missing Extra controller")?
                .transform
                .rotation
                .z;
            links::expression(
                scene,
                tag,
                &[("r", extra, from)],
                &format!("r - {}", links::number(rest_roll)),
                (joint_pose, to),
            )?;
        } else {
            links::link(scene, tag, (extra, from), (joint_pose, to))?;
        }
    }
    if let Some(tip) = tip {
        attach_tail(scene, tag, tip, tail)?;
    }
    Ok(())
}

pub(crate) fn run(
    e: &mut Editor,
    _: &str,
    a: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let rig = e.scene.character_rig(root).ok_or("No such rig")?;
    let which = text(a, "module");
    let selected = e.scene.selection.item.and_then(|id| rig.role_of(id));
    let mut modules = rig.module_instances();
    let m = modules
        .iter_mut()
        .find(|m| {
            m.kind == KIND
                && which.map_or_else(
                    || {
                        selected
                            .and_then(|r| r.rsplit_once('.'))
                            .is_some_and(|(id, _)| id == m.id())
                    },
                    |id| id.eq_ignore_ascii_case(&m.id()),
                )
        })
        .ok_or("Select a muscle joint or controller, or give its module id")?;
    let enable = flag(a, "enabled")?.unwrap_or(m.tip.is_none());
    if m.tip.is_some() == enable {
        return Ok(None);
    }
    if !enable
        && let Some(head) = rig.joint(&m.role("head"))
        && e.scene.items.iter().any(|i| {
            crate::skin_commands::skin_op(&e.scene, i.id)
                .is_ok_and(|(_, skin)| skin.joints.contains(&head))
        })
    {
        return Err("Unbind meshes using this muscle before disabling deformation".into());
    }
    m.tip = enable.then(|| m.role("tail"));
    let built = rig.skeleton_group.is_some();
    setup_step(e, root, "Muscle Deformation", |e| {
        e.scene
            .character_rig_mut(root)
            .ok_or("No such rig")?
            .modules = Some(modules);
        if built {
            build_skeleton(&mut e.scene, root)?;
        }
        Ok(true)
    })?;
    Ok(None)
}
