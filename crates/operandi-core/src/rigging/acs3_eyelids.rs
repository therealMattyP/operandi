//! ACS3's std.eyelids and its Eyes module property (Eyelids.lxp,
//! Scripts/modules/eyes.py, 6805cdf6). Adapted from Auto Character System 3
//! by Lukasz Pazera, Copyright (c) 2024 Lukasz Pazera,
//! MIT (LICENSES/MIT-AutoCharacterSystem.txt).

use super::acs3_modules::{Joints, ModuleInstance, Plug};
use super::acs3_templates::TemplateGuide;
use super::{acs3_links as links, acs3_panels};
use crate::character_rig::{CharacterRig, Part, Side, add_locator, build_skeleton};
use crate::character_rig_commands::{flag, setup_step, target_rig};
use crate::locator::LocatorKind;
use crate::rig::{Piece, UserType};
use crate::{Command, Editor, Result, Scene};
use glam::{DMat4, DQuat, DVec3, EulerRot};
use serde_json::{Map, Value};

pub const KIND: &str = "std.eyelids";
const SHARED: [&str; 2] = ["EyesOpen", "EyelidsFollow"];

const LIDS: [(&str, &str, &str, &str); 2] = [
    (
        "upperEyelid",
        "upperEyelidTip",
        "UpperEyelid",
        "Upper Eyelid",
    ),
    (
        "lowerEyelid",
        "lowerEyelidTip",
        "LowerEyelid",
        "Lower Eyelid",
    ),
];

// The module preset's offsets from EyeCenter, normalized by the Biped's 2 m
// reference size. The closed ray and both fitted lid tips are editable.
const GUIDES: [(&str, DVec3); 4] = [
    ("eyeCenter", DVec3::ZERO),
    ("upperEyelid", DVec3::new(0., 0.058 / 2., 0.092 / 2.)),
    ("lowerEyelid", DVec3::new(0., -0.030 / 2., 0.083 / 2.)),
    ("closedEyePoint", DVec3::new(0., 0.012 / 2., 0.101 / 2.)),
];

fn instance(side: Side, owner: &str) -> ModuleInstance {
    ModuleInstance {
        name: "eyelids".into(),
        kind: KIND.into(),
        side,
        plug: Some(Plug {
            module: "head.C".into(),
            socket: "base".into(),
        }),
        owner: Some(owner.into()),
        twin: Some(format!("eyelids.{}", side.other().token())),
        options: vec![],
        count: 0,
        tip: None,
        controller: true,
    }
}

pub(crate) fn owns_panel(role: &str) -> bool {
    role.starts_with("eyelids.") && role.ends_with(".panel")
}

fn eyeball_role(side: Side) -> String {
    format!("eyeball.{}.main", side.token())
}

/// Supply the optional guides to Reset Guides and Fit to Mesh too.
pub(crate) fn extend_template(rig: &CharacterRig, guides: &mut Vec<TemplateGuide>) {
    for m in rig.modules_of_kind(KIND) {
        let eye = eyeball_role(m.side);
        let Some((_, _, at)) = guides.iter().find(|g| g.0 == eye) else {
            continue;
        };
        let at = *at;
        guides.extend(GUIDES.map(|(piece, offset)| {
            let parent = if piece == "eyeCenter" {
                eye.clone()
            } else {
                m.role("eyeCenter")
            };
            (m.role(piece), Some(parent), at + offset)
        }));
    }
}

pub(crate) fn joints(j: &mut Joints, m: &ModuleInstance, parent: Option<&str>) -> Result<()> {
    let center = (j.at)(&m.role("eyeCenter"))?;
    for (rim, tip, _, _) in LIDS {
        let role = j.push(m.role(rim), parent, center, false);
        j.push(m.role(tip), Some(&role), (j.at)(&m.role(rim))?, true);
    }
    Ok(())
}

pub(crate) const CONSTRAINT: &str = "eyelidPitch";
pub(crate) const CHANNELS: [(&str, f64); 11] = [
    ("axis", 2.),
    ("open", 1.),
    ("follow", 0.),
    ("pitch", 0.),
    ("head.X", 0.),
    ("head.Y", 0.),
    ("head.Z", 0.),
    ("eye.X", 0.),
    ("eye.Y", 0.),
    ("eye.Z", 0.),
    ("shared", 1.),
];

pub(crate) fn default_value(name: &str) -> Option<f64> {
    CHANNELS.iter().find_map(|&(n, v)| (n == name).then_some(v))
}

fn quaternion(matrix: DMat4) -> DQuat {
    matrix.to_scale_rotation_translation().1
}

pub(crate) fn constrain(p: &Piece, world: DMat4, get: &dyn Fn(u64) -> DMat4) -> DMat4 {
    let [head, eye] = p.targets.as_slice() else {
        return world;
    };
    let head = get(*head);
    let eye = get(*eye);
    let rotation = |prefix| {
        let a = p.vec3(prefix);
        DQuat::from_euler(EulerRot::XYZ, a.x, a.y, a.z)
    };
    let rest = quaternion(head) * rotation("head.");
    let gaze = quaternion(eye) * rotation("eye.");
    let gaze = if rest.dot(gaze) < 0. { -gaze } else { gaze };
    let aim = rest.slerp(gaze, p.num("follow").clamp(0., 1.));
    let open = p.num("open").max(0.) * p.num("shared").max(0.);
    let pitch = DQuat::from_rotation_x((1. - open) * p.num("pitch"));
    DMat4::from_scale_rotation_translation(
        head.to_scale_rotation_translation().0,
        aim * pitch,
        eye.w_axis.truncate(),
    )
}

fn openness(name: &'static str, display: &'static str) -> links::Channel {
    links::Channel {
        name,
        display,
        ty: UserType::Float,
        default: 1.,
        min: Some(0.),
        max: None,
    }
}

struct Eye<'a> {
    module: &'a ModuleInstance,
    tag: &'a str,
    head: u64,
    eye: u64,
    shared: Option<u64>,
    panel: u64,
}

impl Eye<'_> {
    fn wire_lid(
        &self,
        scene: &mut Scene,
        lid: (&str, &str, &'static str, &'static str),
        center: DMat4,
        closed: DVec3,
    ) -> Result<()> {
        let (rim, tip, channel, display) = lid;
        let rig = scene.character_rig_of(self.eye).ok_or("Missing eye rig")?;
        let guide = rig
            .guide(&self.module.role(rim))
            .ok_or("Missing lid guide")?;
        let joint = rig
            .joint(&self.module.role(rim))
            .ok_or("Missing lid joint")?;
        let tip = rig.joint(&self.module.role(tip)).ok_or("Missing lid tip")?;
        let from = center.w_axis.truncate();
        let to = crate::character_rig::world_pos(scene, guide);
        let id = links::new_id(scene)?;
        let mut p = Piece::new(id, CONSTRAINT, joint, vec![self.head, self.eye]);
        let q = crate::rig_eval::aim_rotation(to - from, center.y_axis.truncate(), &p)
            .unwrap_or_else(|| quaternion(center));
        let v = q.inverse() * (closed - from);
        // Positive X pitches +Z down. The projection keeps the bend in the
        // lid's pitch plane when a fitted closure guide is off-axis.
        p.set("pitch", crate::rig::clean((-v.y).atan2(v.z)))?;
        for (prefix, driver) in [("head.", self.head), ("eye.", self.eye)] {
            let relative = quaternion(scene.world_matrix(driver)?).inverse() * q;
            let (x, y, z) = relative.to_euler(EulerRot::XYZ);
            for (axis, angle) in [("X", x), ("Y", y), ("Z", z)] {
                p.set(&format!("{prefix}{axis}"), crate::rig::clean(angle))?;
            }
        }
        super::acs3_controllers::set_world(
            scene,
            joint,
            DMat4::from_rotation_translation(q, from),
        )?;
        super::acs3_controllers::set_world(scene, tip, DMat4::from_rotation_translation(q, to))?;
        p.names.insert("acs3".into(), self.tag.into());
        scene.animation.rig.pieces.push(p);
        links::ensure_channel(scene, self.panel, openness(channel, display));
        links::expression(
            scene,
            self.tag,
            &[("eye", self.panel, "EyeOpen"), ("lid", self.panel, channel)],
            "eye * lid",
            (id, "open"),
        )?;
        if let Some(panel) = self.shared {
            links::link(scene, self.tag, (panel, SHARED[0]), (id, "shared"))?;
            links::link(scene, self.tag, (panel, SHARED[1]), (id, "follow"))?;
        }
        Ok(())
    }
}

pub(crate) fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).ok_or("No such rig")?.clone();
    let tag = links::tag(KIND, root);
    links::clear(scene, &tag);
    let modules = rig.modules_of_kind(KIND);
    if modules.is_empty() {
        return Ok(());
    }
    let head = rig
        .controller("head.C.base")
        .ok_or("Eyelids need a head controller")?;
    let shared = rig.controller("eyes.C.panel");
    if let Some(id) = shared {
        links::ensure_channel(scene, id, openness(SHARED[0], "Eyes Open"));
        links::ensure_channel(scene, id, links::percent(SHARED[1], "Eyelids Follow", 0.));
    }
    for m in &modules {
        let eye = rig
            .joint(&eyeball_role(m.side))
            .ok_or("Eyelids need an eyeball joint")?;
        let guide = rig
            .guide(&m.role("eyeCenter"))
            .ok_or("Missing eye center guide")?;
        let close = rig
            .guide(&m.role("closedEyePoint"))
            .ok_or("Missing closed eye guide")?;
        let center = scene.world_matrix(guide)?;
        let closed = crate::character_rig::world_pos(scene, close);
        let role = m.role("panel");
        let name = format!("{} (Ctrl)", crate::acs3_biped::base_name(&role));
        let panel = acs3_panels::place(
            scene,
            &rig,
            &role,
            &name,
            head,
            DMat4::from_rotation_translation(quaternion(center), closed),
        )?;
        links::ensure_channel(scene, panel, openness("EyeOpen", "Eye Open"));
        let site = Eye {
            module: m,
            tag: &tag,
            head,
            eye,
            shared,
            panel,
        };
        for lid in LIDS {
            site.wire_lid(scene, lid, center, closed)?;
        }
        let c = scene.character_rig_mut(root).expect("checked");
        c.controllers.retain(|p| p.role != role);
        c.controllers.push(Part { role, item: panel });
    }
    Ok(())
}

fn add_guides(scene: &mut Scene, rig: &CharacterRig, module: &ModuleInstance) -> Result<()> {
    let eye = rig
        .guide(&eyeball_role(module.side))
        .ok_or("Eyelids need both eyeball guides")?;
    let center = crate::character_rig::world_pos(scene, eye);
    let root = scene.world_matrix(rig.root)?;
    let mut parent = eye;
    for (piece, offset) in GUIDES {
        let role = module.role(piece);
        let at = center + root.transform_vector3(offset * rig.reference_size);
        let item = add_locator(
            scene,
            LocatorKind::Guide,
            &rig.guide_name(&role),
            Some(parent),
            at,
        )?;
        if piece == "eyeCenter" {
            parent = item;
        }
        let c = scene.character_rig_mut(rig.root).ok_or("No such rig")?;
        c.guides.push(Part { role, item });
    }
    Ok(())
}

fn remove_guides_and_panels(scene: &mut Scene, rig: &CharacterRig) -> Result<()> {
    let stale: Vec<_> = rig
        .guides
        .iter()
        .chain(&rig.controllers)
        .filter(|p| p.role.starts_with("eyelids."))
        .map(|p| p.item)
        .collect();
    scene.delete_items(&stale, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
    if let Some(item) = rig.controller("eyes.C.panel") {
        scene
            .animation
            .rig
            .user
            .retain(|u| u.item != item || !SHARED.contains(&u.name.as_str()));
        for name in SHARED {
            scene
                .animation
                .channels
                .remove(&crate::animation::ChannelKey::new(item, name));
        }
    }
    Ok(())
}

pub(crate) fn run(e: &mut Editor, _: &str, a: &Map<String, Value>) -> Result<Option<Command>> {
    let root = target_rig(&e.scene, a)?;
    let rig = e.scene.character_rig(root).ok_or("No such rig")?.clone();
    let mut modules = rig.module_instances();
    let owner = modules
        .iter()
        .find(|m| m.kind == "std.eyes")
        .or_else(|| modules.iter().find(|m| m.name == "eyes"))
        .map(ModuleInstance::id)
        .ok_or("This rig has no Eyes module")?;
    let present = modules.iter().any(|m| m.kind == KIND);
    let enabled = flag(a, "enabled")?.unwrap_or(!present);
    if enabled == present {
        return Ok(None);
    }
    setup_step(e, root, "Eyelids", |e| {
        if enabled {
            for side in [Side::Left, Side::Right] {
                let m = instance(side, &owner);
                add_guides(&mut e.scene, &rig, &m)?;
                modules.push(m);
            }
        } else {
            modules.retain(|m| m.kind != KIND);
            remove_guides_and_panels(&mut e.scene, &rig)?;
        }
        e.scene
            .character_rig_mut(root)
            .ok_or("No such rig")?
            .modules = Some(modules);
        if rig.skeleton_group.is_some() {
            build_skeleton(&mut e.scene, root)?;
        }
        Ok(true)
    })?;
    Ok(None)
}
