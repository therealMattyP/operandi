//! `item.channel` table for a falloff item's values (meshop_tool_chain.rs,
//! MSF-03): the first layer's Start and End, Center and Size, Shape,
//! Symmetric, Axis, Solid Core, the Custom shape's In and Out, and the
//! Noise Scale. They are channels like a light's, so they hold keys
//! (animation.rs), show in the Channels list and the Properties rows'
//! key lights, and scripts read and set them by name.
//!
//! Every set is one `Command::MeshOpFalloff(FalloffEdit::Set)`, the edit
//! the falloff's Properties rows and viewport handles already make, so
//! one undo step; posing writes the same layers straight into the item
//! (no undo). Every op the falloff is linked into, on
//! any mesh, then reads the animated value: one falloff, many users
//! (MSF-21).
//!
//! Which channels an item has follows its kind: a Radial falloff has no
//! Start. A key on a channel the item no longer has (the type changed)
//! is skipped while posing, as for any channel whose item can't take it.
//! Falloff groups (MSS-80) have rows, not values, and no channels. A kit's
//! falloff (meshop_kit_falloff.rs) has none yet.
//!
//! Channel names are Operandi's own and provisional (as every table's in
//! channels.rs). A kit's `[[falloff]]` would add its declared fields as
//! channels of the same item the same way: a table whose `applies` checks
//! the item's kind.
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::falloff::{Falloff, FalloffShape, FalloffSymmetric};
use crate::{Command, Scene, ShapeWeights};

/// The Shape choices, as the falloff's Shape row lists them, plus Custom.
/// Curve is read but can't be set from here: its keys are drawn on the
/// falloff's tab.
pub const SHAPES: &[&str] = &["Linear", "Ease-In", "Ease-Out", "Smooth", "Curve", "Custom"];
const SYMMETRIC: &[&str] = &["None", "Start", "End"];
const AXES: &[&str] = &["X", "Y", "Z"];

/// One channel: its name, type, which kinds have it, and how it reads
/// and writes a layer.
struct Spec {
    name: &'static str,
    ty: ChannelType,
    read: fn(&Falloff) -> Option<ChannelValue>,
    write: fn(&mut Falloff, ChannelValue) -> Result<()>,
}

fn float(v: ChannelValue) -> Result<f64> {
    match v {
        ChannelValue::Float(f) => Ok(f),
        ChannelValue::Int(i) => Ok(i as f64),
        _ => Err("Expected a number".into()),
    }
}

fn index(v: ChannelValue, names: &[&str]) -> Result<usize> {
    let i = match v {
        ChannelValue::Enum(i) => i,
        ChannelValue::Int(i) if i >= 0 => i as usize,
        _ => return Err(format!("Expected one of {}", names.join(", "))),
    };
    if i < names.len() {
        Ok(i)
    } else {
        Err(format!("No choice {i}; it takes {}", names.join(", ")))
    }
}

/// The geometric falloffs' Shape, if this kind has one.
fn shape_mut(f: &mut Falloff) -> Option<&mut FalloffShape> {
    match f {
        Falloff::Linear(l) => Some(&mut l.shape),
        Falloff::Radial(r) => Some(&mut r.shape),
        Falloff::Cylinder(c) => Some(&mut c.shape),
        _ => None,
    }
}
fn shape_of(f: &Falloff) -> Option<FalloffShape> {
    shape_mut(&mut f.clone()).copied()
}
fn shape_index(s: FalloffShape) -> usize {
    match s {
        FalloffShape::Linear => 0,
        FalloffShape::EaseIn => 1,
        FalloffShape::EaseOut => 2,
        FalloffShape::Smooth => 3,
        FalloffShape::Curve(_) => 4,
        FalloffShape::Custom { .. } => 5,
    }
}

fn read_shape(f: &Falloff) -> Option<ChannelValue> {
    shape_of(f).map(|s| ChannelValue::Enum(shape_index(s)))
}
fn write_shape(f: &mut Falloff, v: ChannelValue) -> Result<()> {
    let i = index(v, SHAPES)?;
    let s = shape_mut(f).ok_or("This falloff has no Shape")?;
    if shape_index(*s) == i {
        return Ok(());
    }
    *s = match i {
        0 => FalloffShape::Linear,
        1 => FalloffShape::EaseIn,
        2 => FalloffShape::EaseOut,
        3 => FalloffShape::Smooth,
        4 => return Err("A Curve shape is drawn on the falloff's tab".into()),
        _ => FalloffShape::CUSTOM,
    };
    Ok(())
}

/// Custom shape's In (`true`) or Out.
fn custom(f: &Falloff, ease_in: bool) -> Option<f64> {
    match shape_of(f)? {
        FalloffShape::Custom {
            ease_in: i,
            ease_out: o,
        } => Some(if ease_in { i } else { o }),
        _ => None,
    }
}
fn set_custom(f: &mut Falloff, ease_in: bool, v: ChannelValue) -> Result<()> {
    let x = float(v)?;
    match shape_mut(f) {
        Some(FalloffShape::Custom {
            ease_in: i,
            ease_out: o,
        }) => {
            *(if ease_in { i } else { o }) = x;
            Ok(())
        }
        _ => Err("In and Out belong to the Custom shape".into()),
    }
}

fn solid_core_mut(f: &mut Falloff) -> Option<&mut f64> {
    match f {
        Falloff::Radial(r) => Some(&mut r.solid_core),
        Falloff::Cylinder(c) => Some(&mut c.solid_core),
        _ => None,
    }
}

/// A vector component of the layer: Linear's Start (`'s'`) or End
/// (`'e'`), Radial's and Cylinder's Center (`'c'`) or Size (`'z'`).
fn vector_mut(f: &mut Falloff, which: char) -> Option<&mut glam::DVec3> {
    match (f, which) {
        (Falloff::Linear(l), 's') => Some(&mut l.start),
        (Falloff::Linear(l), 'e') => Some(&mut l.end),
        (Falloff::Radial(r), 'c') => Some(&mut r.center),
        (Falloff::Radial(r), 'z') => Some(&mut r.size),
        (Falloff::Cylinder(c), 'c') => Some(&mut c.center),
        (Falloff::Cylinder(c), 'z') => Some(&mut c.size),
        _ => None,
    }
}

/// A distance channel for one vector component.
macro_rules! component {
    ($name:literal, $which:literal, $axis:literal) => {
        Spec {
            name: $name,
            ty: ChannelType::Distance,
            read: |f| vector_mut(&mut f.clone(), $which).map(|v| ChannelValue::Float(v[$axis])),
            write: |f, v| {
                let x = float(v)?;
                let v = vector_mut(f, $which).ok_or("This falloff has no such value")?;
                v[$axis] = x;
                Ok(())
            },
        }
    };
}

/// Every falloff channel. Keep the order: the tables below index it.
const SPECS: &[Spec] = &[
    component!("startX", 's', 0),
    component!("startY", 's', 1),
    component!("startZ", 's', 2),
    component!("endX", 'e', 0),
    component!("endY", 'e', 1),
    component!("endZ", 'e', 2),
    component!("cenX", 'c', 0),
    component!("cenY", 'c', 1),
    component!("cenZ", 'c', 2),
    component!("sizeX", 'z', 0),
    component!("sizeY", 'z', 1),
    component!("sizeZ", 'z', 2),
    Spec {
        name: "shape",
        ty: ChannelType::Enum(SHAPES),
        read: read_shape,
        write: write_shape,
    },
    Spec {
        name: "easeIn",
        ty: ChannelType::Float,
        read: |f| custom(f, true).map(ChannelValue::Float),
        write: |f, v| set_custom(f, true, v),
    },
    Spec {
        name: "easeOut",
        ty: ChannelType::Float,
        read: |f| custom(f, false).map(ChannelValue::Float),
        write: |f, v| set_custom(f, false, v),
    },
    Spec {
        name: "symmetric",
        ty: ChannelType::Enum(SYMMETRIC),
        read: |f| match f {
            Falloff::Linear(l) => Some(ChannelValue::Enum(match l.symmetric {
                FalloffSymmetric::None => 0,
                FalloffSymmetric::Start => 1,
                FalloffSymmetric::End => 2,
            })),
            _ => None,
        },
        write: |f, v| {
            let i = index(v, SYMMETRIC)?;
            let Falloff::Linear(l) = f else {
                return Err("Only a Linear falloff is Symmetric".into());
            };
            l.symmetric = [
                FalloffSymmetric::None,
                FalloffSymmetric::Start,
                FalloffSymmetric::End,
            ][i];
            Ok(())
        },
    },
    Spec {
        name: "axis",
        ty: ChannelType::Enum(AXES),
        read: |f| match f {
            Falloff::Cylinder(c) => Some(ChannelValue::Enum(c.axis)),
            _ => None,
        },
        write: |f, v| {
            let i = index(v, AXES)?;
            let Falloff::Cylinder(c) = f else {
                return Err("Only a Cylinder falloff has an Axis".into());
            };
            c.axis = i;
            Ok(())
        },
    },
    Spec {
        name: "solidCore",
        ty: ChannelType::Percent,
        read: |f| solid_core_mut(&mut f.clone()).map(|c| ChannelValue::Float(*c)),
        write: |f, v| {
            let x = float(v)?;
            *solid_core_mut(f).ok_or("Only Radial and Cylinder falloffs have a Solid Core")? = x;
            Ok(())
        },
    },
    Spec {
        name: "noiseScale",
        ty: ChannelType::Distance,
        read: |f| match f {
            Falloff::Noise(n) => Some(ChannelValue::Float(n.scale)),
            _ => None,
        },
        write: |f, v| {
            let x = float(v)?;
            let Falloff::Noise(n) = f else {
                return Err("Only a Noise falloff has a Noise Scale".into());
            };
            n.scale = x;
            Ok(())
        },
    },
];

/// Falloff item `target`'s layers, when it's a falloff (not a group).
fn layers(scene: &Scene, target: Target) -> Option<&ShapeWeights> {
    let Target::Item(id) = target else {
        return None;
    };
    let f = scene.item(id)?.falloff.as_deref()?;
    (!f.is_group() && f.kit.is_none()).then_some(&f.layers)
}

fn applies(n: usize, scene: &Scene, target: Target) -> bool {
    layers(scene, target).is_some_and(|l| (SPECS[n].read)(&l.first).is_some())
}

fn get(n: usize, scene: &Scene, target: Target) -> Option<ChannelValue> {
    (SPECS[n].read)(&layers(scene, target)?.first)
}

/// `layers` with channel `n` set to `value`, checked.
fn with(n: usize, layers: &ShapeWeights, value: ChannelValue) -> Result<ShapeWeights> {
    let mut next = layers.clone();
    (SPECS[n].write)(&mut next.first, value)?;
    next.first.validate()?;
    Ok(next)
}

fn set(n: usize, scene: &Scene, target: Target, value: ChannelValue) -> Result<Command> {
    let Target::Item(falloff) = target else {
        return Err("Not a falloff".into());
    };
    let now = layers(scene, target).ok_or("Not a falloff (a group has no values)")?;
    Ok(Command::falloff_values(falloff, with(n, now, value)?))
}

macro_rules! channel {
    ($n:literal) => {
        Channel {
            name: SPECS[$n].name,
            ty: SPECS[$n].ty,
            applies: |s, t| applies($n, s, t),
            get: |s, t| get($n, s, t),
            set: |s, t, v| set($n, s, t, v),
        }
    };
}

/// The falloff items' channels (channels.rs `TABLES`).
pub static ITEM: &[Channel] = &[
    channel!(0),
    channel!(1),
    channel!(2),
    channel!(3),
    channel!(4),
    channel!(5),
    channel!(6),
    channel!(7),
    channel!(8),
    channel!(9),
    channel!(10),
    channel!(11),
    channel!(12),
    channel!(13),
    channel!(14),
    channel!(15),
    channel!(16),
    channel!(17),
    channel!(18),
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_matches_the_specs() {
        assert_eq!(ITEM.len(), SPECS.len());
        for (c, s) in ITEM.iter().zip(SPECS) {
            assert_eq!(c.name, s.name);
        }
    }
}
