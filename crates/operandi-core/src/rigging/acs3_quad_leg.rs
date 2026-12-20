//! The ACS3 quadruped leg, R2 QL-01 through QL-22. The front and rear
//! legs have the same wiring. The knee's offset from the hip-to-hock
//! line determines the pole direction.
//!
//! Based on Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT: LICENSES/MIT-AutoCharacterSystem.txt.

use crate::Result;
use crate::acs3_controllers::{Look, Shape, circle, cube, set_world, sphere};
use crate::character_rig::{CharacterRig, Part, Side, add_locator};
use crate::locator::LocatorKind;
use crate::rig::Piece;
use crate::rigging::acs3_links as links;
use crate::rigging::acs3_modules::{Ctrls, Joints, ModuleInstance, QUAD_LEG};
use crate::rigging::acs3_panels::{AUTO_STEPPED, IK_STRETCH, IKFK, SOFT_IK};
use crate::rigging::acs3_preset_quadruped::{Guides, bilateral, module as preset_module};
use crate::scene::{RotationOrder, Scene};
use glam::{DMat4, DQuat, DVec3};

const FK: [(&str, &str); 5] = [
    ("upLeg", "Upper"),
    ("lowLeg", "Lower"),
    ("ankle", "Foot"),
    ("toeBase", "FootToeBase"),
    ("toe", "FootToe"),
];
const GUIDE_NAMES: [&str; 8] = [
    "upLeg", "lowLeg", "foot", "toeBase", "toe", "toeTip", "heel", "tipPivot",
];
const AUTO_AIM: &str = "IKFootAutoAim";
const ISOLATE: &str = "IsolateOrientation";
const ENABLE_STRETCH: &str = "EnableStretching";
const GOAL: &str = "hockGoal";
/// Half a percent of upper and lower bone length, per QL-17.
// QL-20 allows up to sixteen joints including the section joint.
const MAX_TWIST_JOINTS: u32 = 15;
const DEFAULT_SOFT_IK: f64 = 0.005;
/// Default pole offset as a fraction of upper plus lower length (QL-04).
const POLE_DISTANCE: f64 = 1.;
/// Relative shape sizes for the new controls (R2 gives shapes, not sizes).
const RING: f64 = 0.026;
const MARKER: f64 = 0.019;

pub(crate) fn module(name: &str, side: Side, plug: (&str, &str)) -> ModuleInstance {
    let mut m = preset_module(name, QUAD_LEG, side, Some(plug));
    m.options = vec!["thighTwist".into(), "shinTwist".into()];
    m
}

pub(crate) fn guides(out: &mut Guides, name: &str, side: Side, parent: &str, at: [[f64; 3]; 8]) {
    let upper = format!("{name}.{}.upLeg", side.token());
    let foot = format!("{name}.{}.foot", side.token());
    let parents = [parent, &upper, &upper, &foot, &foot, &foot, &foot, &foot];
    let rows = std::array::from_fn::<_, 8, _>(|i| (GUIDE_NAMES[i], Some(parents[i]), at[i]));
    bilateral(out, name, side, &rows);
}

pub(super) fn joints(j: &mut Joints, m: &ModuleInstance, parent: Option<&str>) -> Result<()> {
    let bones = ["upLeg", "lowLeg", "ankle", "toeBase", "toe", "toeTip"];
    let mut at = Vec::with_capacity(bones.len());
    for guide in &GUIDE_NAMES[..bones.len()] {
        at.push((j.at)(&m.role(guide))?);
    }
    let mut last = parent.map(str::to_string);
    let first = j.out.len();
    for (i, bone) in bones.into_iter().enumerate() {
        last = Some(j.push(m.role(bone), last.as_deref(), at[i], i == bones.len() - 1));
        if i < 2 {
            let count = m.option(j.o, i).min(MAX_TWIST_JOINTS);
            for k in 1..=count {
                let position = at[i].lerp(at[i + 1], f64::from(k) / (f64::from(count) + 1.));
                last = Some(j.push(
                    m.role(&format!("{bone}Twist{k}")),
                    last.as_deref(),
                    position,
                    false,
                ));
            }
        }
    }
    for p in &mut j.out[first..] {
        let piece = p.role.rsplit('.').next().unwrap_or_default();
        let renamed = match piece {
            "toeBase" => "footToe".into(),
            "toe" => "footToeTip".into(),
            "toeTip" => "footTip".into(),
            p if p.starts_with("upLegTwist") => p.replacen("upLegTwist", "upTwist", 1),
            p if p.starts_with("lowLegTwist") => p.replacen("lowLegTwist", "lowTwist", 1),
            _ => continue,
        };
        p.name = crate::acs3_biped::base_name(&m.role(&renamed));
    }
    Ok(())
}

pub(super) fn controllers(c: &mut Ctrls, m: &ModuleInstance, parent: Option<&str>) {
    let hip = m.role("upLeg");
    let mut last = c.push(m, m.role("spaceOffset"), "SpaceOffset", parent, "upLeg");
    let plan = c.out.last_mut().expect("SpaceOffset was added");
    plan.at = Some((hip.clone(), hip));
    plan.look = sphere(MARKER);
    for (role, name) in FK {
        last = c.push(m, m.role(role), name, Some(&last), role);
        c.out.last_mut().expect("FK control was added").look = circle(RING);
    }
}

pub(crate) fn special(role: &str) -> bool {
    matches!(
        role.rsplit('.').next(),
        Some(
            "ikMain"
                | "revTipPivot"
                | "revToe"
                | "revToeBase"
                | "footAutoAim"
                | "revFoot"
                | GOAL
                | "ikOrientation"
                | "poleVector"
                | "quadStretch"
                | "quadSwitcher"
        )
    )
}

pub(crate) fn look(role: &str) -> Option<Look> {
    Some(match role.rsplit('.').next()? {
        "ikMain" | "revToe" | "revToeBase" | "revFoot" => cube(RING, MARKER, RING, 0.),
        "revTipPivot" => Look {
            shape: Shape::Pyramid,
            size: DVec3::splat(MARKER),
            offset: DVec3::ZERO,
        },
        "poleVector" => Look {
            shape: Shape::Rhombus,
            size: DVec3::splat(MARKER),
            offset: DVec3::ZERO,
        },
        "ikOrientation" | "quadSwitcher" => circle(RING),
        "quadStretch" => Look {
            shape: Shape::Cylinder,
            size: DVec3::splat(MARKER),
            offset: DVec3::ZERO,
        },
        _ => return None,
    })
}

pub(crate) fn build(scene: &mut Scene, before: &CharacterRig) -> Result<()> {
    let rig = scene
        .character_rig(before.root)
        .ok_or("No such rig")?
        .clone();
    let modules = rig.modules_of_kind(QUAD_LEG);
    if modules.is_empty() {
        return Ok(());
    }
    let tag = links::tag("quadLeg", rig.root);
    links::clear(scene, &tag);
    let mut made = Vec::new();
    for m in modules {
        let limb = Limb::from_rig(scene, &rig, &m)?;
        let mut build = LegBuild {
            scene,
            before,
            module: &m,
            tag: &tag,
            made: &mut made,
        };
        build.wire(&limb, &rig)?;
    }
    let rig = scene.character_rig_mut(rig.root).expect("checked");
    rig.controllers
        .retain(|p| !made.iter().any(|m| m.role == p.role));
    rig.controllers.extend(made);
    Ok(())
}

struct Limb {
    fk: [u64; 5],
    frames: [DMat4; 5],
    space_offset: u64,
    rig_space: u64,
    group: u64,
    heel: DVec3,
    tip: DVec3,
}

impl Limb {
    fn from_rig(scene: &Scene, rig: &CharacterRig, module: &ModuleInstance) -> Result<Self> {
        let mut fk = [0; 5];
        let mut frames = [DMat4::IDENTITY; 5];
        for (i, (piece, _)) in FK.iter().enumerate() {
            let role = module.role(piece);
            fk[i] = rig
                .controller(&role)
                .ok_or_else(|| format!("Missing {role} controller"))?;
            frames[i] = scene.world_matrix(fk[i])?;
        }
        let guide = |piece: &str| {
            let role = module.role(piece);
            let id = rig
                .guide(&role)
                .filter(|id| scene.item(*id).is_some())
                .ok_or_else(|| format!("Missing {role} guide"))?;
            Ok::<_, String>(scene.world_matrix(id)?.w_axis.truncate())
        };
        Ok(Self {
            fk,
            frames,
            space_offset: rig
                .controller(&module.role("spaceOffset"))
                .ok_or("No FK space")?,
            rig_space: crate::rigging::acs3_base::rig_space(scene, rig.root),
            group: rig.controllers_group.ok_or("No Controllers group")?,
            heel: guide("heel")?,
            tip: guide("tipPivot")?,
        })
    }

    fn pole(&self, rig_forward: DVec3) -> DVec3 {
        let [hip, knee, ankle, ..] = self.frames.map(|m| m.w_axis.truncate());
        let axis = (ankle - hip).normalize_or_zero();
        let to_knee = knee - hip;
        let bend = (to_knee - axis * to_knee.dot(axis)).try_normalize();
        let forward = (rig_forward - axis * rig_forward.dot(axis)).normalize_or_zero();
        knee + bend.unwrap_or(forward) * (hip.distance(knee) + knee.distance(ankle)) * POLE_DISTANCE
    }
}

struct LegBuild<'a> {
    scene: &'a mut Scene,
    before: &'a CharacterRig,
    module: &'a ModuleInstance,
    tag: &'a str,
    made: &'a mut Vec<Part>,
}

impl LegBuild<'_> {
    fn wire(&mut self, limb: &Limb, rig: &CharacterRig) -> Result<()> {
        let [_, lower, ankle, toe_base, toe] = limb.fk;
        let [hip, knee, hock, ball, _] = limb.frames.map(|m| m.w_axis.truncate());
        let (_, root_turn, _) = self
            .scene
            .world_matrix(rig.root)?
            .to_scale_rotation_translation();
        let square = |p| DMat4::from_rotation_translation(root_turn, p);
        let forward = root_turn * DVec3::Z;
        let pivot_turn = (ball - limb.heel).reject_from_normalized(root_turn * DVec3::Y);
        let heel_frame = |p| {
            DMat4::from_rotation_translation(
                pivot_turn.try_normalize().map_or(root_turn, |d| {
                    DQuat::from_rotation_arc(forward, d) * root_turn
                }),
                p,
            )
        };
        let heel = self.item("ikMain", "Heel", limb.rig_space, heel_frame(limb.heel))?;
        let tip = self.item("revTipPivot", "RevFootTipPivot", heel, heel_frame(limb.tip))?;
        let toes = self.item("revToe", "RevFootToeIK", tip, limb.frames[4])?;
        let ball_roll = self.item("revToeBase", "RevFootToeBaseIK", tip, limb.frames[3])?;
        let foot_at_ball = DMat4::from_rotation_translation(
            limb.frames[2].to_scale_rotation_translation().1,
            ball,
        );
        let aim = self.item(
            "footAutoAim",
            "FootToeBaseToHip_Aim",
            ball_roll,
            foot_at_ball,
        )?;
        let foot = self.item("revFoot", "RevFoot", aim, foot_at_ball)?;
        let goal = self.item(GOAL, "HockGoal", foot, limb.frames[2])?;
        let pole = self.item(
            "poleVector",
            "PoleVector",
            limb.rig_space,
            square(limb.pole(forward)),
        )?;
        let orient_axis = (hock - hip).try_normalize().unwrap_or(-DVec3::Y);
        let orient = self.item(
            "ikOrientation",
            "IKOrientation",
            lower,
            DMat4::from_rotation_translation(DQuat::from_rotation_arc(DVec3::Z, orient_axis), knee),
        )?;
        let stretch = self.item(
            "quadStretch",
            "Stretch",
            limb.space_offset,
            square(hip.lerp(hock, 0.5)),
        )?;
        let switch = self.item(
            "quadSwitcher",
            "IKFKSwitcher",
            limb.group,
            square(hock.lerp(ball, 0.5)),
        )?;
        let panel = self.item(
            "panel",
            "Panel",
            limb.group,
            square(hip + root_turn * DVec3::Y * (RING * rig.reference_size)),
        )?;
        self.channels(panel, rig);
        lock(self.scene, orient, &["pos", "rot.X", "rot.Y", "scl"]);
        self.rotation_orders(limb);
        self.ik(limb, goal, pole, panel, orient)?;
        for (item, driver) in [(ankle, foot), (toe_base, ball_roll), (toe, toes)] {
            let follow = self.rotation(item, driver)?;
            self.stepped(panel, (follow, "influence"))?;
        }
        for (item, driver, channel) in [
            (limb.space_offset, limb.rig_space, ISOLATE),
            (switch, ankle, ""),
        ] {
            if channel.is_empty() {
                let follow = self.piece("transform", item, vec![driver])?;
                let offset =
                    self.scene.world_matrix(driver)?.inverse() * self.scene.world_matrix(item)?;
                self.scene
                    .animation
                    .rig
                    .piece_mut(follow)
                    .expect("created")
                    .set_offset_matrix(offset);
            } else {
                let follow = self.rotation(item, driver)?;
                links::link(
                    self.scene,
                    self.tag,
                    (panel, channel),
                    (follow, "influence"),
                )?;
            }
        }
        self.auto_aim(limb, aim, ball_roll, panel)?;
        self.stretch(rig, limb, stretch, panel)?;
        self.twist(rig, limb, panel)?;
        Ok(())
    }

    fn item(&mut self, role: &str, label: &str, parent: u64, world: DMat4) -> Result<u64> {
        place(
            self.scene,
            self.before,
            self.made,
            self.module,
            (role, label),
            parent,
            world,
        )
    }

    fn channels(&mut self, panel: u64, rig: &CharacterRig) {
        let mut soft = links::percent(SOFT_IK, "Soft IK", DEFAULT_SOFT_IK);
        soft.max = Some(0.1);
        for channel in [
            links::percent(IKFK, "IK Blending", 1.),
            links::percent(AUTO_STEPPED, "Auto Stepped Blending", 1.),
            links::percent(IK_STRETCH, "IK Stretching", 0.),
            links::percent(ISOLATE, "Isolate Orientation", 0.),
            links::percent(AUTO_AIM, "IK Foot Auto Aim", 1.),
            links::percent("UpperAutoTwist", "Upper Auto Twist", 1.),
            links::percent("LowerAutoTwist", "Lower Auto Twist", 1.),
            links::angle("UpperManualTwist", "Upper Manual Twist"),
            links::angle("LowerManualTwist", "Lower Manual Twist"),
            soft,
            links::percent(
                "UpperMinimumTwist",
                "Upper Minimum Twist",
                if rig.options.thigh_twist < 2 {
                    0.25
                } else {
                    0.
                },
            ),
            links::percent(
                "UpperMaximumTwist",
                "Upper Maximum Twist",
                if rig.options.thigh_twist == 1 {
                    0.75
                } else {
                    1.
                },
            ),
            links::percent("LowerMinimumTwist", "Lower Minimum Twist", 0.),
            links::percent(
                "LowerMaximumTwist",
                "Lower Maximum Twist",
                if rig.options.shin_twist == 1 { 0.5 } else { 1. },
            ),
            links::boolean(ENABLE_STRETCH, "Enable Stretching", false),
        ] {
            links::ensure_channel(self.scene, panel, channel);
        }
    }

    fn rotation_orders(&mut self, limb: &Limb) {
        for (index, id) in [limb.space_offset].into_iter().chain(limb.fk).enumerate() {
            lock(self.scene, id, &["pos", "scl"]);
            if let Some(item) = self.scene.item_mut(id) {
                let t = &mut item.transform;
                let turn = t.rotation_order().quat(t.rotation);
                let order = if index <= 3 {
                    RotationOrder::Zxy
                } else {
                    RotationOrder::Zyx
                };
                t.set_rotation_order(order);
                t.rotation = t.angles_for(turn).map(crate::rig::clean);
            }
        }
    }

    fn piece(&mut self, kind: &str, item: u64, targets: Vec<u64>) -> Result<u64> {
        piece(self.scene, self.tag, kind, item, targets)
    }

    fn rotation(&mut self, item: u64, driver: u64) -> Result<u64> {
        let relative =
            self.scene.world_matrix(driver)?.inverse() * self.scene.world_matrix(item)?;
        let id = self.piece("rotation", item, vec![driver])?;
        self.scene
            .animation
            .rig
            .piece_mut(id)
            .expect("created")
            .set_offset_matrix(relative);
        Ok(id)
    }

    fn ik(&mut self, limb: &Limb, goal: u64, pole: u64, panel: u64, orient: u64) -> Result<()> {
        let [upper, lower, ankle, ..] = limb.fk;
        let id = self.piece(crate::ik::TWO_BONE, upper, vec![goal])?;
        let p = self.scene.animation.rig.piece_mut(id).expect("created");
        p.names.insert("mid".into(), lower.to_string());
        p.names.insert("end".into(), ankle.to_string());
        p.refs.insert("pole".into(), pole);
        self.stepped(panel, (id, "blend"))?;
        for (item, from, to) in [(panel, IK_STRETCH, "stretch"), (panel, SOFT_IK, "soft")] {
            links::link(self.scene, self.tag, (item, from), (id, to))?;
        }
        // IKOrientation spins relative to its rest frame, whose local Z
        // Euler component can be nonzero on a non-planar leg.
        let rest = self
            .scene
            .item(orient)
            .ok_or("Missing IKOrientation")?
            .transform
            .rotation
            .z;
        links::expression(
            self.scene,
            self.tag,
            &[("r", orient, "rot.Z")],
            &format!("r - {}", links::number(rest)),
            (id, "orient"),
        )?;
        Ok(())
    }

    fn stepped(&mut self, panel: u64, to: (u64, &str)) -> Result<()> {
        links::expression(
            self.scene,
            self.tag,
            &[("b", panel, IKFK), ("s", panel, AUTO_STEPPED)],
            "b * (1 - s) + floor(b) * s",
            to,
        )?;
        Ok(())
    }

    fn auto_aim(&mut self, limb: &Limb, item: u64, roll: u64, panel: u64) -> Result<()> {
        let hip = limb.frames[0].w_axis.truncate();
        let ball = limb.frames[3].w_axis.truncate();
        let turn = self
            .scene
            .world_matrix(item)?
            .to_scale_rotation_translation()
            .1;
        let up = self.scene.world_matrix(roll)?.x_axis.truncate();
        let id = self.piece("direction", item, vec![limb.space_offset])?;
        let p = self.scene.animation.rig.piece_mut(id).expect("created");
        p.refs.insert("upItem".into(), roll);
        p.set("axis", 2.)?;
        p.set("negative", 1.)?;
        p.set("upAxis", 0.)?;
        let rest = crate::rig_eval::aim_rotation(hip - ball, up, p).unwrap_or(turn);
        p.set_offset_matrix(DMat4::from_quat(rest.inverse() * turn));
        links::link(self.scene, self.tag, (panel, AUTO_AIM), (id, "influence"))?;
        Ok(())
    }

    fn stretch(&mut self, rig: &CharacterRig, limb: &Limb, stretch: u64, panel: u64) -> Result<()> {
        // Length lives in the two child offsets, which the FK hierarchy
        // and the IK solver both read. Thickness affects the bind joints.
        let enabled = ("e", panel, ENABLE_STRETCH);
        for id in &limb.fk[1..3] {
            let rest = self
                .scene
                .item(*id)
                .ok_or("No length controller")?
                .transform
                .translation;
            for (axis, value) in ["X", "Y", "Z"].into_iter().zip(rest.to_array()) {
                if value.abs() > 1e-12 {
                    links::expression(
                        self.scene,
                        self.tag,
                        &[enabled, ("s", stretch, "scl.Z")],
                        &format!("{} * (1 + e * (s - 1))", links::number(value)),
                        (*id, &format!("pos.{axis}")),
                    )?;
                }
            }
        }
        for bone in ["upLeg", "lowLeg"] {
            let Some(joint) = rig.joint(&self.module.role(bone)) else {
                continue;
            };
            let follow = self
                .scene
                .animation
                .rig
                .pieces
                .iter()
                .find(|p| p.item == joint && p.kind == "transform")
                .map(|p| p.id);
            if let Some(follow) = follow {
                for channel in ["offset.scl.X", "offset.scl.Y"] {
                    links::expression(
                        self.scene,
                        self.tag,
                        &[enabled, ("s", stretch, "scl.X")],
                        "1 + e * (s - 1)",
                        (follow, channel),
                    )?;
                }
            }
        }
        Ok(())
    }

    fn twist(&mut self, rig: &CharacterRig, limb: &Limb, panel: u64) -> Result<()> {
        for (i, (bone, prefix)) in [("upLeg", "Upper"), ("lowLeg", "Lower")]
            .into_iter()
            .enumerate()
        {
            let from = limb.fk[i];
            let to = limb.fk[i + 1];
            let count = self.module.option(&rig.options, i).min(MAX_TWIST_JOINTS);
            let (source, reference) = if i == 0 {
                (from, limb.space_offset)
            } else {
                (limb.fk[2], from)
            };
            let axis = (limb.frames[i + 1].w_axis - limb.frames[i].w_axis)
                .truncate()
                .normalize_or_zero();
            let sq = self
                .scene
                .world_matrix(source)?
                .to_scale_rotation_translation()
                .1;
            let rq = self
                .scene
                .world_matrix(reference)?
                .to_scale_rotation_translation()
                .1;
            for k in 0..=count {
                let role = if k == 0 {
                    self.module.role(bone)
                } else {
                    self.module.role(&format!("{bone}Twist{k}"))
                };
                let joint = rig
                    .joint(&role)
                    .ok_or_else(|| format!("Missing {role} joint"))?;
                if k > 0 {
                    let position = self.piece("position", joint, vec![from, to])?;
                    let fraction = f64::from(k) / (f64::from(count) + 1.);
                    let p = self
                        .scene
                        .animation
                        .rig
                        .piece_mut(position)
                        .expect("created");
                    p.set("weight.0", 1. - fraction)?;
                    p.set("weight.1", fraction)?;
                    self.rotation(joint, from)?;
                }
                let jq = self
                    .scene
                    .world_matrix(joint)?
                    .to_scale_rotation_translation()
                    .1;
                let id = self.piece(super::acs3_twist::KIND, joint, vec![source])?;
                let p = self.scene.animation.rig.piece_mut(id).expect("created");
                p.refs.insert("reference".into(), reference);
                p.set_offset_matrix(DMat4::from_quat(rq.inverse() * sq));
                for (index, name) in ["X", "Y", "Z"].into_iter().enumerate() {
                    p.set(&format!("axis.{name}"), (rq.inverse() * axis)[index])?;
                    p.set(&format!("own.{name}"), (jq.inverse() * axis)[index])?;
                }
                let fraction = links::number(f64::from(k) / f64::from(count.max(1)));
                let share = format!("lo + (hi - lo) * {fraction}");
                // The upper controller already includes its full roll.
                let auto = if i == 0 {
                    format!("a * ({share} - 1)")
                } else {
                    format!("a * ({share})")
                };
                let lo = format!("{prefix}MinimumTwist");
                let hi = format!("{prefix}MaximumTwist");
                links::expression(
                    self.scene,
                    self.tag,
                    &[
                        ("a", panel, &format!("{prefix}AutoTwist")),
                        ("lo", panel, &lo),
                        ("hi", panel, &hi),
                    ],
                    &auto,
                    (id, "amount"),
                )?;
                links::expression(
                    self.scene,
                    self.tag,
                    &[
                        ("m", panel, &format!("{prefix}ManualTwist")),
                        ("lo", panel, &lo),
                        ("hi", panel, &hi),
                    ],
                    &format!("m * ({share})"),
                    (id, "add"),
                )?;
            }
        }
        Ok(())
    }
}

fn lock(scene: &mut Scene, id: u64, channels: &[&str]) {
    scene.animation.locked.extend(
        channels
            .iter()
            .map(|name| crate::animation::ChannelKey::new(id, name)),
    );
}

pub(super) fn guide_name(role: &str) -> String {
    let (module, piece) = role.rsplit_once('.').unwrap_or(("", role));
    let piece = match piece {
        "toeBase" => "footToeBase",
        "toe" => "footToe",
        "toeTip" => "footToeTip",
        "tipPivot" => "footTipPivot",
        _ => return crate::acs3_biped::guide_name(role),
    };
    crate::acs3_biped::guide_name(&format!("{module}.{piece}"))
}

pub(super) fn piece(
    scene: &mut Scene,
    tag: &str,
    kind: &str,
    item: u64,
    targets: Vec<u64>,
) -> Result<u64> {
    let id = links::new_id(scene)?;
    let mut p = Piece::new(id, kind, item, targets);
    p.names.insert("acs3".into(), tag.into());
    scene.animation.rig.pieces.push(p);
    Ok(id)
}

pub(super) fn place(
    scene: &mut Scene,
    before: &CharacterRig,
    made: &mut Vec<Part>,
    module: &ModuleInstance,
    (piece, label): (&str, &str),
    parent: u64,
    world: DMat4,
) -> Result<u64> {
    let role = module.role(piece);
    let visible = look(&role).is_some() || piece == "panel" || piece == "bend";
    let id = if let Some(id) = before
        .controller(&role)
        .filter(|i| scene.item(*i).is_some())
    {
        if scene.item(id).and_then(|i| i.parent) != Some(parent) {
            scene.set_parent(id, Some(parent), true)?;
        }
        id
    } else {
        let name = format!(
            "{}_{label}{}",
            crate::acs3_biped::base_name(&module.role("")).trim_end_matches('_'),
            if visible { " (Ctrl)" } else { "" }
        );
        let kind = if visible {
            LocatorKind::Controller
        } else {
            LocatorKind::Group
        };
        let id = add_locator(scene, kind, &name, Some(parent), world.w_axis.truncate())?;
        if !visible && let Some(item) = scene.item_mut(id) {
            item.visible = false;
        }
        id
    };
    set_world(scene, id, world)?;
    made.push(Part { role, item: id });
    Ok(id)
}

/// QL-13/15. Visibility comes from the same settings as the solver.
pub(crate) fn hidden(scene: &Scene, rig: &CharacterRig, id: u64) -> bool {
    let Some(part) = rig.controllers.iter().find(|p| p.item == id) else {
        return false;
    };
    let Some((module, piece)) = part.role.rsplit_once('.') else {
        return false;
    };
    let is_fk = piece == "spaceOffset" || FK.iter().any(|(role, _)| *role == piece);
    let is_ik = matches!(
        piece,
        "ikMain"
            | "revTipPivot"
            | "revToe"
            | "revToeBase"
            | "revFoot"
            | "poleVector"
            | "ikOrientation"
    );
    if !(is_fk || is_ik || piece == "quadStretch")
        || rig.controller(&format!("{module}.ikMain")).is_none()
    {
        return false;
    }
    let Some(panel) = rig.controller(&format!("{module}.panel")) else {
        return false;
    };
    let read = |channel, default| links::value(scene, panel, channel).unwrap_or(default);
    if piece == "quadStretch" {
        return read(ENABLE_STRETCH, 0.) <= 0.;
    }
    let (blend, step) = (read(IKFK, 1.), read(AUTO_STEPPED, 1.));
    let amount = blend * (1. - step) + blend.floor() * step;
    if is_fk { amount >= 1. } else { amount <= 0. }
}

/// QL-14, through the existing Switch IK/FK command. Biped limbs use
/// the original handler and pose matching.
pub(crate) fn switch(
    editor: &mut crate::Editor,
    command: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> Result<Option<crate::Command>> {
    use super::character_rig_commands::{flag, run, target_rig, text};
    let root = target_rig(&editor.scene, args)?;
    let rig = editor
        .scene
        .character_rig(root)
        .ok_or("No such rig")?
        .clone();
    let selected = editor
        .scene
        .selection
        .item
        .and_then(|item| rig.role_of(item));
    let limb = text(args, "limb")
        .map(str::trim)
        .or_else(|| selected.and_then(|role| role.rsplit_once('.').map(|(module, _)| module)));
    let Some(module) = rig
        .modules_of_kind(QUAD_LEG)
        .into_iter()
        .find(|m| Some(m.id().as_str()) == limb)
    else {
        return run(editor, command, args);
    };
    let ctrl = |role| {
        rig.controller(&module.role(role))
            .ok_or_else(|| format!("Build Skeleton to create {}", module.role(role)))
    };
    let panel = ctrl("panel")?;
    let now = links::value(&editor.scene, panel, IKFK).unwrap_or(1.);
    let ik = match text(args, "to")
        .map(str::trim)
        .unwrap_or("toggle")
        .to_ascii_lowercase()
        .as_str()
    {
        "toggle" => now < 0.5,
        "ik" => true,
        "fk" => false,
        _ => return Err("to is ik, fk or toggle".into()),
    };
    let matching = flag(args, "match")?.unwrap_or(true);
    editor.anim_step(if ik { "Switch to IK" } else { "Switch to FK" }, |e| {
        let scene = &mut e.scene;
        let limb = Limb::from_rig(scene, &rig, &module)?;
        let posed = crate::rig_eval::evaluate(scene);
        let mut fk = limb.frames;
        for (world, id) in fk.iter_mut().zip(limb.fk) {
            if let Some(posed) = posed.world.get(&id) {
                *world = *posed;
            }
        }
        set_blend(scene, panel, if ik { 1. } else { 0. })?;
        if matching && ik {
            match_reverse_foot(
                scene,
                &limb,
                fk,
                [
                    ctrl("ikMain")?,
                    ctrl("revFoot")?,
                    ctrl(GOAL)?,
                    ctrl("revToeBase")?,
                    ctrl("revToe")?,
                    ctrl("poleVector")?,
                ],
            )?;
        } else if matching {
            for (id, desired) in limb.fk.into_iter().zip(fk) {
                set_posed_world(scene, id, desired)?;
            }
        }
        Ok(true)
    })?;
    Ok(None)
}

fn set_blend(scene: &mut Scene, panel: u64, blend: f64) -> Result<()> {
    scene
        .animation
        .rig
        .user_channel_mut(panel, IKFK)
        .ok_or("No quadruped IK blending channel")?
        .set(IKFK, blend)?;
    Ok(())
}

fn match_reverse_foot(
    scene: &mut Scene,
    limb: &Limb,
    fk: [DMat4; 5],
    [heel, foot, goal, ball, toe, pole]: [u64; 6],
) -> Result<()> {
    use crate::rig_commands::evaluated_world;
    let [hip, knee, hock, ..] = fk.map(|world| world.w_axis.truncate());
    let pos = |matrix: DMat4| matrix.w_axis.truncate();
    let rotation = |matrix: DMat4| matrix.to_scale_rotation_translation().1;
    let foot_to_ankle = scene.world_matrix(foot)?.inverse() * limb.frames[2];
    let heel_to_goal = evaluated_world(scene, heel).inverse() * evaluated_world(scene, goal);
    set_posed_world(scene, heel, fk[2] * heel_to_goal.inverse())?;
    for (id, target) in [
        (ball, fk[3]),
        (toe, fk[4]),
        (foot, fk[2] * foot_to_ankle.inverse()),
    ] {
        let at = pos(evaluated_world(scene, id));
        set_posed_world(
            scene,
            id,
            DMat4::from_rotation_translation(rotation(target), at),
        )?;
    }
    // Match the hock after the reverse-foot joints have turned.
    let delta = hock - pos(evaluated_world(scene, goal));
    let world = evaluated_world(scene, heel);
    set_posed_world(
        scene,
        heel,
        DMat4::from_rotation_translation(rotation(world), pos(world) + delta),
    )?;
    let axis = (hock - hip).normalize_or_zero();
    let world = evaluated_world(scene, pole);
    if let Some(bend) = (knee - hip).reject_from_normalized(axis).try_normalize() {
        set_posed_world(
            scene,
            pole,
            DMat4::from_rotation_translation(
                rotation(world),
                knee + bend * pos(world).distance(knee),
            ),
        )?;
    }
    Ok(())
}

fn set_posed_world(scene: &mut Scene, item: u64, world: DMat4) -> Result<()> {
    let space = super::acs3_spaces::parent_space(scene, item);
    let (scale, rotation, translation) = (space.inverse() * world).to_scale_rotation_translation();
    let transform = &mut scene.item_mut(item).ok_or("Missing controller")?.transform;
    transform.translation = translation.map(crate::rig::clean);
    transform.rotation = transform.angles_for(rotation).map(crate::rig::clean);
    transform.scale = scale.map(crate::rig::clean);
    Ok(())
}
