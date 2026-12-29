//! Quadruped and the common layout helpers used by Rex (R2).
//! Preset data from Auto Character System 3 by Lukasz Pazera
//! (github.com/lukpazera/AutoCharacterSystem at 6805cdf6), Copyright (c)
//! 2024 Lukasz Pazera, MIT: LICENSES/MIT-AutoCharacterSystem.txt.

use super::acs3_templates::{Template, TemplateGuide};
use crate::acs3_biped;
use crate::character_rig::{BipedOptions, Side};
use crate::rigging::acs3_modules::{
    ADV_JOINT, AIM_AT_JOINT, BASE, FK_CHAIN, JOINT, ModuleInstance, Plug, SPINE,
};
use crate::rigging::{acs3_preset_rex as rex, acs3_quad_leg as leg};
use glam::{DQuat, DVec3};

pub const PRESET: &str = "quadruped";
/// Reference size stored in Quadruped.lxp, in metres.
pub const HEIGHT: f64 = 1.2;

pub const TEMPLATE: Template = Template {
    preset: PRESET,
    names: &["quadruped"],
    label: "Quadruped",
    rig_kind: "",
    guides: |o| guides(o.spine),
    modules: module_list,
    look: acs3_biped::look,
    embed: acs3_biped::embed_of,
    fields: &FIELDS,
    options: || BipedOptions {
        spine: NUMBERED_VERTEBRAE,
        neck: 3,
        thigh_twist: 2,
        shin_twist: 1,
        ..BipedOptions::default()
    },
    serial_vertebrae: true,
};
const C: Side = Side::Centre;
const R: Side = Side::Right;
const L: Side = Side::Left;

/// The spine option counts the numbered guides; ACS3 includes Chest in
/// its count of four vertebrae.
const NUMBERED_VERTEBRAE: u32 = 3;
pub const FIELDS: [(&str, u32, u32); 6] = [
    ("spine", 2, 8),
    ("neck", 1, 4),
    ("upperArmTwist", 0, 4),
    ("forearmTwist", 0, 4),
    ("thighTwist", 0, 15),
    ("shinTwist", 0, 15),
];

pub(crate) type Guides = Vec<TemplateGuide>;

pub(crate) fn is_preset(preset: &str) -> bool {
    matches!(preset, PRESET | rex::PRESET)
}

pub(crate) fn module(
    name: &str,
    kind: &str,
    side: Side,
    plug: Option<(&str, &str)>,
) -> ModuleInstance {
    ModuleInstance {
        name: name.into(),
        kind: kind.into(),
        side,
        plug: plug.map(|(module, socket)| Plug {
            module: module.into(),
            socket: socket.into(),
        }),
        owner: None,
        twin: (side != C).then(|| format!("{name}.{}", side.other().token())),
        options: Vec::new(),
        count: 0,
        tip: None,
        controller: kind != BASE,
    }
}

pub(crate) fn body() -> Vec<ModuleInstance> {
    let mut spine = module("spine", SPINE, C, Some(("root.C", "main")));
    spine.options.push("spine".into());
    vec![
        module("base", BASE, C, None),
        module("root", JOINT, C, Some(("base.C", "main"))),
        spine,
    ]
}

pub(crate) fn chain(name: &str, side: Side, plug: (&str, &str), segments: u32) -> ModuleInstance {
    let mut m = module(name, FK_CHAIN, side, Some(plug));
    m.count = segments;
    m.tip = Some(m.role("tip"));
    m
}

pub(crate) fn head(neck_socket: &str) -> [ModuleInstance; 2] {
    let mut head = module("head", ADV_JOINT, C, Some(("neck.C", neck_socket)));
    head.tip = Some(head.role("tip"));
    let mut jaw = module("jaw", JOINT, C, Some(("head.C", "base")));
    jaw.tip = Some(jaw.role("tip"));
    [head, jaw]
}

pub(crate) fn shoulder(side: Side, tip: String) -> ModuleInstance {
    let mut shoulder = module("shoulder", AIM_AT_JOINT, side, Some(("spine.C", "chest")));
    shoulder.tip = Some(tip);
    shoulder
}

pub fn module_list() -> Vec<ModuleInstance> {
    let mut list = body();
    for side in [R, L] {
        list.push(leg::module("backLeg", side, ("spine.C", "root")));
    }
    for side in [R, L] {
        let shoulder_id = format!("shoulder.{}", side.token());
        let front = leg::module("frontLeg", side, (&shoulder_id, "base"));
        list.push(shoulder(side, front.role("upLeg")));
        list.push(front);
    }
    list.push(chain("tail", C, ("spine.C", "root"), 3));
    list.push(neck(3));
    list.extend(head("end"));
    for side in [R, L] {
        list.push(chain("ear", side, ("head.C", "base"), 2));
    }
    list
}

pub(crate) fn neck(segments: u32) -> ModuleInstance {
    let mut m = chain("neck", C, ("spine.C", "chest"), segments);
    m.options.push("neck".into());
    m
}

pub(crate) fn guide(out: &mut Guides, role: &str, parent: Option<&str>, at: [f64; 3]) {
    out.push((
        role.into(),
        parent.map(str::to_string),
        DVec3::from_array(at),
    ));
}

pub(crate) fn bilateral(
    out: &mut Guides,
    module: &str,
    side: Side,
    rows: &[(&str, Option<&str>, [f64; 3])],
) {
    for &(piece, parent, mut at) in rows {
        if side == L {
            at[0] = -at[0];
        }
        guide(
            out,
            &format!("{module}.{}.{piece}", side.token()),
            parent,
            at,
        );
    }
}

pub(crate) fn chain_guides(
    out: &mut Guides,
    module: &str,
    side: Side,
    parent: &str,
    points: &[[f64; 3]],
) {
    let id = format!("{module}.{}", side.token());
    let first = format!("{id}.seg1");
    for (i, &point) in points.iter().enumerate() {
        let piece = if i + 1 == points.len() {
            "tip".into()
        } else {
            format!("seg{}", i + 1)
        };
        let mut at = point;
        if side == L {
            at[0] = -at[0];
        }
        guide(
            out,
            &format!("{id}.{piece}"),
            Some(if i == 0 { parent } else { &first }),
            at,
        );
    }
}

pub(crate) fn spine_guides(out: &mut Guides, n: u32, points: [[f64; 3]; 6]) {
    guide(out, "spine.C.root", Some("root.C.main"), points[0]);
    for i in 1..=n {
        let at = if n == NUMBERED_VERTEBRAE {
            DVec3::from_array(points[i as usize])
        } else {
            DVec3::from_array(points[1]).lerp(
                DVec3::from_array(points[4]),
                f64::from(i - 1) / f64::from(n),
            )
        };
        guide(
            out,
            &format!("spine.C.vertebra{i}"),
            Some("spine.C.root"),
            at.to_array(),
        );
    }
    guide(out, "spine.C.chest", Some("spine.C.root"), points[4]);
    guide(out, "spine.C.chestTip", Some("spine.C.chest"), points[5]);
}

pub(crate) fn head_guides(out: &mut Guides, points: [[f64; 3]; 4]) {
    guide(out, "head.C.base", Some("neck.C.tip"), points[0]);
    guide(out, "head.C.tip", Some("head.C.base"), points[1]);
    guide(out, "jaw.C.main", Some("head.C.base"), points[2]);
    guide(out, "jaw.C.tip", Some("jaw.C.main"), points[3]);
}

const BACK: [[f64; 3]; 8] = [
    [-0.082222, 0.593861, -0.216837],
    [-0.082222, 0.394336, -0.211720],
    [-0.082222, 0.255665, -0.390404],
    [-0.082222, 0.062103, -0.401712],
    [-0.082222, 0.043886, -0.369518],
    [-0.082222, 0.009000, -0.333000],
    [-0.082222, 0.000775, -0.382710],
    [-0.082222, 0.000775, -0.302821],
];
const FRONT: [[f64; 3]; 8] = [
    [-0.082222, 0.521861, 0.347163],
    [-0.082222, 0.361878, 0.271877],
    [-0.082222, 0.118084, 0.284147],
    [-0.082222, 0.068686, 0.300424],
    [-0.082222, 0.028675, 0.318492],
    [-0.082222, 0.004582, 0.361965],
    [-0.082222, -0.000192, 0.300279],
    [-0.082222, -0.000192, 0.372318],
];

pub fn guides(n: u32) -> Guides {
    let mut out = Vec::new();
    guide(&mut out, "root.C.main", None, [0., 0.622, -0.236]);
    spine_guides(
        &mut out,
        n,
        [
            [0., 0.646, -0.220],
            [0., 0.646, -0.094506],
            [0., 0.646, -0.008843],
            [0., 0.646, 0.087732],
            [0., 0.646, 0.184308],
            [0., 0.646, 0.320823],
        ],
    );
    for side in [R, L] {
        leg::guides(&mut out, "backLeg", side, "spine.C.root", BACK);
        bilateral(
            &mut out,
            "shoulder",
            side,
            &[("base", Some("spine.C.chest"), [-0.082, 0.612, 0.272])],
        );
        let shoulder = format!("shoulder.{}.base", side.token());
        leg::guides(&mut out, "frontLeg", side, &shoulder, FRONT);
    }
    chain_guides(
        &mut out,
        "tail",
        C,
        "spine.C.root",
        &[
            [0., 0.640, -0.279],
            [0., 0.640, -0.329],
            [0., 0.640, -0.379],
            [0., 0.640, -0.429],
        ],
    );
    chain_guides(
        &mut out,
        "neck",
        C,
        "spine.C.chest",
        &[
            [0., 0.625, 0.337],
            [0., 0.677197, 0.387406],
            [0., 0.747378, 0.455179],
            [0., 0.807488, 0.513226],
        ],
    );
    head_guides(
        &mut out,
        [
            [0., 0.822, 0.526],
            [0., 0.822, 0.736],
            [0., 0.783667, 0.535778],
            [0., 0.768906, 0.689069],
        ],
    );
    for side in [R, L] {
        chain_guides(
            &mut out,
            "ear",
            side,
            "head.C.base",
            &[
                [-0.076, 0.898, 0.504],
                [-0.097239, 0.855401, 0.504],
                [-0.118478, 0.812802, 0.504],
            ],
        );
    }
    normalize_guides(&mut out, HEIGHT);
    out
}

pub(crate) fn normalize_guides(guides: &mut Guides, height: f64) {
    for (_, _, at) in guides {
        *at /= height;
    }
}

/// Reference orientations in rig space. Child positions in the guide
/// tables are world points, so placement restores them after the turn.
pub(crate) fn guide_turn(preset: &str, role: &str) -> DQuat {
    if preset == rex::PRESET {
        return rex::guide_turn(role);
    }
    match role {
        "tail.C.seg1" => DQuat::from_rotation_y(std::f64::consts::PI),
        "shoulder.R.base" | "shoulder.L.base" => DQuat::from_rotation_x(49.5_f64.to_radians()),
        _ => DQuat::IDENTITY,
    }
}

/// FC-02. The first guide owns the later guides, so turning it reverses
/// the layout while its position and the attached socket stay put.
pub(crate) fn flip_guide(
    editor: &mut crate::Editor,
    _: &str,
    args: &serde_json::Map<String, serde_json::Value>,
) -> crate::Result<Option<crate::Command>> {
    use super::character_rig_commands::{setup_step, target_rig, text};
    let root = target_rig(&editor.scene, args)?;
    let rig = editor.scene.character_rig(root).ok_or("No such rig")?;
    let module = text(args, "module").ok_or("Give an FK chain module (for example tail.C)")?;
    let chain = rig
        .modules_of_kind(FK_CHAIN)
        .into_iter()
        .find(|m| m.id() == module);
    let Some(first) = chain.and_then(|m| rig.guide(&m.role("seg1"))) else {
        return Err(format!("No FK chain guide for {module}"));
    };
    // Earlier templates place some segments beside Seg1. A flip there
    // would need to rotate them separately about Seg1.
    if !is_preset(&rig.preset) {
        return Err("Flip Guide Direction is available on Quadruped and Rex".into());
    }
    setup_step(editor, root, "Flip Guide Direction", |e| {
        let world = e.scene.world_matrix(first)?;
        let (_, q, at) = world.to_scale_rotation_translation();
        let rig_turn = e
            .scene
            .world_matrix(root)?
            .to_scale_rotation_translation()
            .1;
        let flip = DQuat::from_axis_angle(rig_turn * DVec3::Y, std::f64::consts::PI);
        crate::acs3_controllers::set_world(
            &mut e.scene,
            first,
            glam::DMat4::from_rotation_translation(flip * q, at),
        )?;
        Ok(true)
    })?;
    Ok(None)
}

/// Extra FK chain pieces for R2 (FC-04). Each Bend offset adds to its
/// segment's own rotation without editing the segment's animation.
pub(crate) fn build_chains(
    scene: &mut crate::Scene,
    before: &crate::character_rig::CharacterRig,
) -> crate::Result<()> {
    use super::acs3_links as links;
    if !is_preset(&before.preset) {
        return Ok(());
    }
    let built = scene
        .character_rig(before.root)
        .ok_or("No such rig")?
        .clone();
    let tag = links::tag("presetFkChain", before.root);
    links::clear(scene, &tag);
    let mut made = Vec::new();
    for module in built.modules_of_kind(FK_CHAIN) {
        build_chain(scene, before, &built, &module, &tag, &mut made)?;
    }
    let stale: Vec<u64> = before
        .controllers
        .iter()
        .filter(|p| chain_special(&p.role))
        .filter(|p| !made.iter().any(|new| new.item == p.item))
        .map(|p| p.item)
        .collect();
    if !stale.is_empty() {
        scene.delete_items(&stale, crate::item_delete::ChildrenOnDelete::MoveToRoot)?;
    }
    let rig = scene.character_rig_mut(before.root).expect("checked");
    rig.controllers
        .retain(|p| !made.iter().any(|m| m.role == p.role));
    rig.controllers.extend(made);
    Ok(())
}

fn build_chain(
    scene: &mut crate::Scene,
    before: &crate::character_rig::CharacterRig,
    built: &crate::character_rig::CharacterRig,
    module: &ModuleInstance,
    tag: &str,
    made: &mut Vec<crate::character_rig::Part>,
) -> crate::Result<()> {
    use super::acs3_links as links;
    use crate::acs3_controllers::set_world;
    use crate::scene::RotationOrder;
    let first = built
        .controller(&module.role("seg1"))
        .ok_or("Missing first FK controller")?;
    let parent = scene
        .item(first)
        .and_then(|i| i.parent)
        .ok_or("Missing FK chain parent")?;
    let at = scene.world_matrix(first)?;
    let mut add = |scene: &mut crate::Scene, role: &str, name: &str, parent, at| {
        leg::place(scene, before, made, module, (role, name), parent, at)
    };
    // Bend's rotation is added to every segment, so it has to read zero at
    // rest: this holder carries the chain's own turn (a tail points
    // backwards, a neck leans) instead of Bend.
    let bend_rest = add(scene, "bendRest", "BendRest", parent, at)?;
    let bend = add(scene, "bend", "Bend", bend_rest, at)?;
    let panel = if let Some(id) = built.controller(&module.role("panel")) {
        id
    } else {
        let panel = add(scene, "panel", "Panel", bend, at)?;
        for channel in super::acs3_panels::channels(&module.name) {
            links::ensure_channel(scene, panel, channel);
        }
        panel
    };
    let stretch = add(scene, "chainStretch", "Stretch", parent, at)?;
    for i in 1..=module.option(&built.options, 0) {
        let ctrl = built
            .controller(&module.role(&format!("seg{i}")))
            .ok_or("Missing FK segment")?;
        let parent = scene
            .item(ctrl)
            .and_then(|it| it.parent)
            .ok_or("Missing FK segment parent")?;
        let world = scene.world_matrix(ctrl)?;
        let offset = add(
            scene,
            &format!("bendOffset{i}"),
            "BendOffset",
            parent,
            world,
        )?;
        hand_over_drivers(scene, ctrl, offset);
        scene.set_parent(ctrl, Some(offset), true)?;
        scene
            .item_mut(ctrl)
            .expect("checked")
            .transform
            .set_rotation_order(RotationOrder::Zyx);
        set_world(scene, ctrl, world)?;
        // After placing the reference frame, the Bend rotation is
        // composed in that frame, so all segments bend on their own axes.
        let driven = add(scene, &format!("bendTurn{i}"), "BendTurn", offset, world)?;
        scene.set_parent(ctrl, Some(driven), true)?;
        for channel in ["rot.X", "rot.Y", "rot.Z"] {
            links::link(scene, tag, (bend, channel), (driven, channel))?;
        }
        if i == 1 {
            let id = leg::piece(
                scene,
                tag,
                "rotation",
                offset,
                vec![super::acs3_base::rig_space(scene, built.root)],
            )?;
            let rest = scene
                .world_matrix(super::acs3_base::rig_space(scene, built.root))?
                .inverse()
                * world;
            scene
                .animation
                .rig
                .piece_mut(id)
                .expect("created")
                .set_offset_matrix(rest);
            links::link(scene, tag, (panel, "IsolateOrientation"), (id, "influence"))?;
        }
    }
    if let Some(item) = scene.item_mut(stretch) {
        item.visible = false;
    }
    Ok(())
}

/// `offset` takes over segment controller `ctrl`'s place, so what the
/// shared builders already wired to `ctrl` moves with it: the stretch
/// that sets its position now sets the offset's (else the segment's
/// length counts twice), and its Orientation Space goes, because the
/// chain isolates at its first offset.
fn hand_over_drivers(scene: &mut crate::Scene, ctrl: u64, offset: u64) {
    let pieces = &mut scene.animation.rig.pieces;
    for p in pieces.iter_mut().filter(|p| p.item == ctrl) {
        if p.names.get("driven").is_some_and(|d| d.starts_with("pos.")) {
            p.item = offset;
        }
    }
    let spaces: Vec<u64> = pieces
        .iter()
        .filter(|p| p.item == ctrl && p.kind == super::acs3_isolate::KIND)
        .map(|p| p.id)
        .collect();
    pieces.retain(|p| !spaces.contains(&p.id) && !spaces.contains(&p.item));
}

pub(crate) fn chain_special(role: &str) -> bool {
    let piece = role.rsplit('.').next().unwrap_or_default();
    matches!(piece, "bend" | "bendRest" | "chainStretch")
        || piece.starts_with("bendOffset")
        || piece.starts_with("bendTurn")
}

pub(crate) fn chain_look(role: &str) -> Option<crate::acs3_controllers::Look> {
    // The shared size keeps the Bend control skimmable on small digits.
    const BEND_RADIUS: f64 = 0.012;
    (role.rsplit('.').next() == Some("bend")).then(|| crate::acs3_controllers::sphere(BEND_RADIUS))
}
