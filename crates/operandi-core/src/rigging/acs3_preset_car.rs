//! Car template, based on Auto Character System 3's `Presets/Rigs/Car.lxp`
//! and `Scripts/modules/car_path.py` at 6805cdf6. Copyright (c) 2024 Lukasz
//! Pazera, MIT (LICENSES/MIT-AutoCharacterSystem.txt).
use crate::acs3_controllers::{Look, Shape, circle, cube};
use crate::character_rig::{BipedOptions, Embed, Side};
use crate::rigging::acs3_car::{BASE, PATH_CAR_BODY, PATH_CAR_WHEELS};
use crate::rigging::acs3_modules::{ModuleInstance, Plug};
use crate::rigging::acs3_templates::{Template, TemplateGuide};
use glam::DVec3;

pub(crate) const PRESET: &str = "acs3Car";
pub(crate) const BODY_LEVEL: &str = "body.C.bodyLevel";
pub(crate) const DIMENSIONS: &str = "body.C.dimensions";
pub(crate) const FRONT_AXLE: &str = "frontAxle";
pub(crate) const REAR_AXLE: &str = "rearAxle";

/// The stock preset's reference size and Body Dimensions setup values, in metres.
pub(crate) const REFERENCE_SIZE: f64 = 5.;
pub(crate) const WIDTH: f64 = 1.8;
pub(crate) const HEIGHT: f64 = 2.04;
pub(crate) const FRONT: f64 = 2.25;
pub(crate) const REAR: f64 = 2.25;
pub(crate) const SPACING_RADII: f64 = 2.5;
const AXLE_LENGTH_FRACTION: f64 = 0.35;
const WHEEL_HEIGHT_FRACTION: f64 = 0.3;

// Evaluated setup positions read from the stock Car preset. The property
// script uses the dimensional fractions only when creating new axles.
const BODY_GUIDE: DVec3 = DVec3::new(0., 0.14, 0.);
const FRONT_GUIDE: DVec3 = DVec3::new(-0.9, 0.4575, 1.586);
const REAR_GUIDE: DVec3 = DVec3::new(-0.9, 0.4575, -1.536);

pub const TEMPLATE: Template = Template {
    preset: PRESET,
    names: &["car"],
    label: "Car",
    // The Car preset's rs.root has no RSID.
    rig_kind: "",
    guides: |_| guides(&modules()),
    modules,
    look,
    embed: |_| Embed::Depth,
    fields: &[],
    options: BipedOptions::default,
    serial_vertebrae: false,
};

fn module(name: &str, kind: &str, plug: Option<(&str, &str)>, owned: bool) -> ModuleInstance {
    ModuleInstance {
        name: name.into(),
        kind: kind.into(),
        side: Side::Centre,
        plug: plug.map(|(module, socket)| Plug {
            module: module.into(),
            socket: socket.into(),
        }),
        owner: owned.then(|| "body.C".into()),
        twin: None,
        options: Vec::new(),
        count: 0,
        tip: None,
        controller: kind != PATH_CAR_WHEELS,
    }
}

pub(crate) fn axle(name: &str) -> ModuleInstance {
    module(name, PATH_CAR_WHEELS, Some(("body.C", "path")), true)
}

fn modules() -> Vec<ModuleInstance> {
    vec![
        module("base", BASE, None, false),
        module("body", PATH_CAR_BODY, Some(("base.C", "main")), false),
        axle(FRONT_AXLE),
        axle(REAR_AXLE),
    ]
}

pub(crate) fn wheel_role(axle: &str, side: Side) -> String {
    format!("{axle}.{}.wheel", side.token())
}

pub(crate) fn rear_name(index: usize) -> String {
    if index == 1 {
        REAR_AXLE.into()
    } else {
        format!("{REAR_AXLE}{index}")
    }
}

pub(crate) fn axle_position(width: f64, height: f64, length: f64, front: bool) -> DVec3 {
    let end = if front { 1. } else { -1. };
    DVec3::new(
        -width / 2.,
        WHEEL_HEIGHT_FRACTION * height,
        end * AXLE_LENGTH_FRACTION * length,
    )
}

pub(crate) fn guides(modules: &[ModuleInstance]) -> Vec<TemplateGuide> {
    let body = BODY_GUIDE / REFERENCE_SIZE;
    let mut guides = vec![
        (BODY_LEVEL.into(), None, body),
        (DIMENSIONS.into(), Some(BODY_LEVEL.into()), body),
    ];
    let mut rear_index = 0;
    for axle in modules.iter().filter(|m| m.kind == PATH_CAR_WHEELS) {
        let point = if axle.name == FRONT_AXLE {
            FRONT_GUIDE
        } else {
            let shift = f64::from(rear_index) * SPACING_RADII * REAR_GUIDE.y;
            rear_index += 1;
            REAR_GUIDE - DVec3::Z * shift
        };
        guides.push((
            wheel_role(&axle.name, Side::Right),
            None,
            point / REFERENCE_SIZE,
        ));
    }
    guides
}

pub(crate) fn look(module: &str, piece: &str) -> Look {
    match (module, piece) {
        ("body", "main") => cube(
            WIDTH / REFERENCE_SIZE,
            HEIGHT / REFERENCE_SIZE,
            (FRONT + REAR) / REFERENCE_SIZE,
            0.,
        ),
        ("body", "multiPivot") => Look {
            shape: Shape::Pyramid,
            // A compact handle inside the body outline.
            size: DVec3::new(0.06, 0.06, 0.1),
            offset: DVec3::ZERO,
        },
        ("body", "panel") => circle(0.06),
        _ => crate::rigging::acs3_base::look(),
    }
}
