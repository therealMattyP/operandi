//! `item.channel` table for Section Cut items (section_cut.rs). Every set
//! is one `Command::EditSectionCut` (one undo step).
use super::section_cut::SectionCut;
use crate::channels::{Channel, ChannelType, ChannelValue, Result, Target};
use crate::{Command, Scene};

fn cut(scene: &Scene, target: Target) -> Option<&SectionCut> {
    match target {
        Target::Item(id) => scene.item(id)?.section_cut.as_deref(),
        _ => None,
    }
}

fn is_cut(scene: &Scene, target: Target) -> bool {
    cut(scene, target).is_some()
}

fn edit(scene: &Scene, target: Target, change: impl FnOnce(&mut SectionCut)) -> Result<Command> {
    let (Target::Item(item), Some(old)) = (target, cut(scene, target)) else {
        return Err("Not a Section Cut".into());
    };
    let mut cut = old.clone();
    change(&mut cut);
    Ok(Command::EditSectionCut {
        item,
        cut: Box::new(cut),
    })
}

fn float(v: ChannelValue) -> Result<f64> {
    match v {
        ChannelValue::Float(f) => Ok(f),
        ChannelValue::Int(i) => Ok(i as f64),
        _ => Err("Expected a number".into()),
    }
}

fn boolean(v: ChannelValue) -> Result<bool> {
    match v {
        ChannelValue::Bool(b) => Ok(b),
        _ => Err("Expected true or false".into()),
    }
}

pub(crate) static ITEM: &[Channel] = &[
    Channel {
        name: "cutRadius",
        ty: ChannelType::Float,
        applies: is_cut,
        get: |s, t| cut(s, t).map(|c| ChannelValue::Float(c.radius)),
        set: |s, t, x| {
            let radius = float(x)?;
            edit(s, t, |c| c.radius = radius)
        },
    },
    Channel {
        name: "cutOwnMaterial",
        ty: ChannelType::Bool,
        applies: is_cut,
        get: |s, t| cut(s, t).map(|c| ChannelValue::Bool(c.own_material)),
        set: |s, t, x| {
            let on = boolean(x)?;
            edit(s, t, |c| c.own_material = on)
        },
    },
    Channel {
        name: "cutShowBox",
        ty: ChannelType::Bool,
        applies: is_cut,
        get: |s, t| cut(s, t).map(|c| ChannelValue::Bool(c.show_box)),
        set: |s, t, x| {
            let on = boolean(x)?;
            edit(s, t, |c| c.show_box = on)
        },
    },
];
