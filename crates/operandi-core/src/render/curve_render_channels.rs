//! `item.channel` table for a mesh item's Render Curves rows
//! (curve_render.rs), so they can be keyed: End from 0 to 100 % draws a
//! curve. Each set is one undo step through the panel's own command.
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::render::curve_render::{CurveRender, CurveRenderEdit as Edit, CurveUnits};
use crate::{Command, Scene};

const UNITS: &[&str] = &["Meters", "Pixels"];

fn curves(scene: &Scene, target: Target) -> Option<CurveRender> {
    let Target::Item(id) = target else {
        return None;
    };
    let item = scene.item(id).filter(|i| i.is_mesh())?;
    Some(scene.curve_rows(item).cloned().unwrap_or_default())
}

fn is_mesh(scene: &Scene, target: Target) -> bool {
    matches!(target, Target::Item(id) if scene.item(id).is_some_and(|i| i.is_mesh()))
}

fn edit(target: Target, edit: Edit) -> Result<Command> {
    match target {
        Target::Item(id) => Ok(edit.command(id)),
        _ => Err("Not a mesh item".into()),
    }
}

fn boolean(v: ChannelValue) -> Result<bool> {
    match v {
        ChannelValue::Bool(b) => Ok(b),
        _ => Err("Expected true or false".into()),
    }
}

fn float(v: ChannelValue) -> Result<f64> {
    match v {
        ChannelValue::Float(f) => Ok(f),
        ChannelValue::Int(n) => Ok(n as f64),
        _ => Err("Expected a number".into()),
    }
}

pub(crate) static CHANNELS: &[Channel] = &[
    Channel {
        name: "renderCurves",
        ty: ChannelType::Bool,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Bool(c.enable)),
        set: |_, t, v| edit(t, Edit::Enable(boolean(v)?)),
    },
    Channel {
        name: "curveUnits",
        ty: ChannelType::Enum(UNITS),
        applies: is_mesh,
        get: |s, t| {
            curves(s, t).map(|c| ChannelValue::Enum(usize::from(c.units == CurveUnits::Pixels)))
        },
        set: |_, t, v| match v {
            ChannelValue::Enum(i) => {
                let units = *CurveUnits::ALL.get(i).ok_or("Unknown Curve Units")?;
                edit(t, Edit::Units(units))
            }
            _ => Err("Expected one of the choices".into()),
        },
    },
    Channel {
        name: "curveRadius",
        ty: ChannelType::Float,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Float(c.radius)),
        set: |_, t, v| edit(t, Edit::Radius(float(v)?)),
    },
    Channel {
        name: "curvePixelRadius",
        ty: ChannelType::Float,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Float(c.pixel_radius)),
        set: |_, t, v| edit(t, Edit::PixelRadius(float(v)?)),
    },
    Channel {
        name: "curvePolygonTubes",
        ty: ChannelType::Bool,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Bool(c.polygon_tubes)),
        set: |_, t, v| edit(t, Edit::PolygonTubes(boolean(v)?)),
    },
    Channel {
        name: "curveSides",
        ty: ChannelType::Int,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Int(i64::from(c.sides))),
        set: |_, t, v| {
            let n = float(v)?;
            if !(n.fract() == 0.0 && (0.0..=f64::from(u32::MAX)).contains(&n)) {
                return Err("Sides must be a whole number".into());
            }
            edit(t, Edit::Sides(n as u32))
        },
    },
    Channel {
        name: "curveStart",
        ty: ChannelType::Float,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Float(c.start)),
        set: |_, t, v| edit(t, Edit::Start(float(v)?)),
    },
    Channel {
        name: "curveEnd",
        ty: ChannelType::Float,
        applies: is_mesh,
        get: |s, t| curves(s, t).map(|c| ChannelValue::Float(c.end)),
        set: |_, t, v| edit(t, Edit::End(float(v)?)),
    },
];
