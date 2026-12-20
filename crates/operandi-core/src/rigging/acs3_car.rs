//! The Auto Rig's Car body and axles, based on the ACS3 Path Car presets
//! and `Scripts/modules/car_path.py` (Lukasz Pazera, MIT, 6805cdf6).
mod commands;
mod path;

pub(crate) use commands::run;
pub(crate) use path::{BODY_PIVOT, KIND, constrain, inputs, transform_refs};

use crate::acs3_controllers::{Look, set_world};
use crate::character_rig::{CharacterRig, Side, add_locator};
use crate::locator::LocatorKind;
use crate::rig::{Piece, UserType};
use crate::rigging::acs3_links::{self as links, Channel};
use crate::rigging::acs3_modules::{Ctrls, Joints, ModuleInstance};
use crate::rigging::acs3_preset_car::{self as preset, BODY_LEVEL, DIMENSIONS, FRONT_AXLE};
use crate::{Result, Scene};
use glam::{DMat4, DVec3};

pub const BASE: &str = "base";
pub const PATH_CAR_BODY: &str = "std.pathCarBody";
pub const PATH_CAR_WHEELS: &str = "std.pathCarWheels";
const PATH: &str = "body.C.path";
const MAIN: &str = "body.C.main";
const PIVOT: &str = "body.C.multiPivot";
const PANEL: &str = "body.C.panel";
const BASE_ROLE: &str = "base.C.main";

pub(crate) fn is_car(rig: &CharacterRig) -> bool {
    rig.preset == preset::PRESET
}

pub(crate) fn body_joints(j: &mut Joints, m: &ModuleInstance) -> Result<()> {
    let position = (j.at)(BODY_LEVEL)?;
    let path = j.push(m.role("path"), None, position, false);
    j.push(m.role("main"), Some(&path), position, true);
    Ok(())
}

pub(crate) fn wheel_joints(j: &mut Joints, m: &ModuleInstance, parent: Option<&str>) -> Result<()> {
    for side in [Side::Right, Side::Left] {
        let role = preset::wheel_role(&m.name, side);
        let position = (j.at)(&role)?;
        j.push(role, parent, position, true);
    }
    Ok(())
}

/// Only the right wheel is fitted. Its twin is reflected in the rig's plane.
pub(crate) fn reflected_guide(scene: &Scene, rig: &CharacterRig, role: &str) -> Option<DVec3> {
    if !is_car(rig) || !role.ends_with(".L.wheel") {
        return None;
    }
    let guide = scene.item(rig.guide(&crate::character_rig::twin_role(role))?)?;
    Some(crate::character_rig::mirror(
        scene,
        rig,
        crate::character_rig::world_pos(scene, guide.id),
    ))
}

pub(crate) fn base_controller(c: &mut Ctrls, m: &ModuleInstance) {
    c.push(m, BASE_ROLE.into(), "Main", None, "main");
    let p = c.out.last_mut().expect("just pushed");
    p.at = Some((PATH.into(), PATH.into()));
    p.ground = true;
}

pub(crate) fn body_controllers(c: &mut Ctrls, m: &ModuleInstance, parent: Option<&str>) {
    c.push(m, MAIN.into(), "Main", parent, "main");
    // Place Main at the body bind. The pivot constraint drives that bind
    // after combining Main and MultiPivot.
    c.out.last_mut().expect("just pushed").at = Some((MAIN.into(), MAIN.into()));
    for (role, name, piece) in [
        (PIVOT, "MultiPivot", "multiPivot"),
        (PANEL, "Panel", "panel"),
    ] {
        c.push(m, role.into(), name, Some(MAIN), piece);
        c.out.last_mut().expect("just pushed").at = Some((MAIN.into(), MAIN.into()));
    }
}

pub(crate) fn panel_look(rig: &CharacterRig, role: &str) -> Option<Look> {
    (is_car(rig) && role == PANEL).then(|| preset::look("body", "panel"))
}

fn dimension_channels(size: f64) -> [Channel; 4] {
    let scale = size / preset::REFERENCE_SIZE;
    [
        ("BodyWidth", "Body Width", preset::WIDTH),
        ("BodyHeight", "Body Height", preset::HEIGHT),
        ("BodyFrontPoint", "Body Front Point", preset::FRONT),
        ("BodyRearPoint", "Body Rear Point", preset::REAR),
    ]
    .map(|(name, display, value)| Channel {
        name,
        display,
        ty: UserType::Distance,
        default: scale * value,
        min: Some(0.),
        max: None,
    })
}

pub(crate) fn guide_channels(scene: &mut Scene, root: u64) {
    let Some((item, size)) = scene
        .character_rig(root)
        .filter(|rig| is_car(rig))
        .and_then(|rig| rig.guide(DIMENSIONS).map(|id| (id, rig.reference_size)))
    else {
        return;
    };
    for channel in dimension_channels(size) {
        links::ensure_channel(scene, item, channel);
    }
}

fn dimensions(scene: &Scene, rig: &CharacterRig) -> [f64; 4] {
    let item = rig.guide(DIMENSIONS);
    dimension_channels(rig.reference_size).map(|c| {
        item.and_then(|i| links::value(scene, i, c.name))
            .unwrap_or(c.default)
    })
}

/// Car binds have explicit +Z forward, including the leaf wheel joints.
/// They do not use the direction of the first child as their forward axis.
pub(crate) fn align(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).expect("rig built");
    if is_car(rig) {
        let (_, turn, origin) = scene.world_matrix(root)?.to_scale_rotation_translation();
        let positions: Vec<_> = rig
            .joints
            .iter()
            .map(|joint| {
                let position = if joint.role == PATH {
                    origin
                } else {
                    crate::character_rig::world_pos(scene, joint.item)
                };
                (joint.item, position)
            })
            .collect();
        for (item, position) in positions {
            set_world(
                scene,
                item,
                DMat4::from_rotation_translation(turn, position),
            )?;
        }
    }
    Ok(())
}

fn path_mesh(scene: &Scene, bind: u64) -> Option<u64> {
    let target = *scene
        .animation
        .rig
        .on(bind)
        .find(|p| p.kind == KIND)?
        .targets
        .first()?;
    scene.item(target).map(|item| item.id)
}

fn make_path(scene: &mut Scene, root: u64, size: f64) -> Result<u64> {
    let saved = scene.selection.clone();
    scene.new_mesh_named(Some("Body_PathMesh".into()))?;
    let mesh_id = scene.selection.item.expect("new mesh");
    scene.selection = saved;
    scene.set_parent(mesh_id, Some(root), false)?;
    // A straight starter path. Preserve the preset's 20 reference-size span,
    // running forward so Offset zero starts with the fitted heading.
    const STARTER_PATH_SPAN: f64 = 20.;
    let mesh = crate::Mesh {
        vertices: vec![DVec3::ZERO, DVec3::Z * (size * STARTER_PATH_SPAN)],
        ..Default::default()
    };
    let (mesh, _) = crate::curve_commands::make_curve(&mesh, &[0, 1], false)?;
    scene.item_mut(mesh_id).expect("new mesh").mesh = mesh.into();
    Ok(mesh_id)
}

/// Keep banking upstream of the animator's Main control, on a separate
/// transform so posing Main does not bake banking into its local channels.
fn bank_carrier(scene: &mut Scene, tag: &str, parent: u64, world: DMat4) -> Result<u64> {
    let existing = scene
        .animation
        .rig
        .pieces
        .iter()
        .find(|p| {
            p.kind == KIND && p.flag("bank") && p.names.get("acs3").is_some_and(|name| name == tag)
        })
        .map(|p| p.item)
        .filter(|&id| scene.item(id).is_some());
    let carrier = match existing {
        Some(id) => {
            scene.set_parent(id, Some(parent), true)?;
            id
        }
        None => add_locator(
            scene,
            LocatorKind::Group,
            "Body_AutoBanker",
            Some(parent),
            world.w_axis.truncate(),
        )?,
    };
    set_world(scene, carrier, world)?;
    Ok(carrier)
}

/// Wire the path frame upstream of the body and both axles. Keep the
/// same path mesh and controller IDs when guides are applied again.
pub(crate) fn build(scene: &mut Scene, root: u64) -> Result<()> {
    let rig = scene.character_rig(root).expect("rig built").clone();
    if !is_car(&rig) {
        return Ok(());
    }
    let path = rig.joint(PATH).ok_or("Missing Car path joint")?;
    let main = rig.controller(MAIN).ok_or("Missing Car body control")?;
    let panel = rig.controller(PANEL).ok_or("Missing Car panel")?;
    let pivot = rig.controller(PIVOT).ok_or("Missing Car pivot control")?;
    let base = rig
        .controller(BASE_ROLE)
        .ok_or("Missing Car base control")?;
    let mesh = match path_mesh(scene, path) {
        Some(mesh) => mesh,
        None => make_path(scene, root, rig.reference_size)?,
    };
    let tag = links::tag("pathCar", root);
    let world = scene.world_matrix(path)?;
    let bank_space = bank_carrier(scene, &tag, path, world)?;
    scene.set_parent(main, Some(bank_space), true)?;
    scene.set_parent(panel, Some(path), true)?;
    path::ensure_channels(scene, panel);

    links::clear(scene, &tag);
    let [width, height, front, rear] = dimensions(scene, &rig);
    let mut frame = Piece::new(links::new_id(scene)?, KIND, path, vec![mesh]);
    frame.refs.insert("panel".into(), panel);
    frame.refs.insert("base".into(), base);
    let rest = scene
        .world_to_local(base)?
        .transform_point3(world.w_axis.truncate());
    for (axis, value) in ["X", "Y", "Z"].into_iter().zip(rest.to_array()) {
        frame.values.insert(format!("rest.{axis}"), value);
    }
    set_world(
        scene,
        panel,
        world * DMat4::from_translation(DVec3::Y * height),
    )?;
    path::install(scene, &tag, frame);

    let mut bank = Piece::new(links::new_id(scene)?, KIND, bank_space, vec![mesh]);
    bank.refs.insert("panel".into(), panel);
    bank.values.insert("bank".into(), 1.);
    bank.values.insert("bodyLength".into(), front + rear);
    path::install(scene, &tag, bank);

    let joint = rig.joint(MAIN).ok_or("Missing Car body joint")?;
    let mut body = Piece::new(links::new_id(scene)?, BODY_PIVOT, joint, vec![main, pivot]);
    for (key, value) in [("width", width), ("front", front), ("rear", rear)] {
        body.values.insert(key.into(), value);
    }
    path::install(scene, &tag, body);

    let root_inverse = scene.world_matrix(root)?.inverse();
    for axle in rig.modules_of_kind(PATH_CAR_WHEELS) {
        for side in [Side::Right, Side::Left] {
            let joint = rig
                .joint(&preset::wheel_role(&axle.name, side))
                .ok_or("Missing Car wheel joint")?;
            let station =
                root_inverse.transform_point3(crate::character_rig::world_pos(scene, joint));
            let mut wheel = Piece::new(links::new_id(scene)?, KIND, joint, vec![mesh]);
            wheel.refs.insert("panel".into(), panel);
            wheel.values.insert("wheel".into(), 1.);
            wheel
                .values
                .insert("steer".into(), f64::from(u8::from(axle.name == FRONT_AXLE)));
            wheel.values.insert("station".into(), station.z);
            wheel.values.insert("radius".into(), station.y.abs());
            path::install(scene, &tag, wheel);
        }
    }
    Ok(())
}
