//! The Whitewater commands (core side): adding a whitewater to a liquid
//! and editing it. They run as `operandi.physics.whitewater.*` lines,
//! like the other physics commands. A Whitewater is removed like any
//! item, by deleting it.
//!
//! The names are Operandi's own placeholders (docs/COMMAND_NAMES.md);
//! placement and defaults are *provisional* (PHYS-Q27).
use serde_json::{Map, Value, json};

use crate::physics::physics_whitewater::WhitewaterEdit;
use crate::physics_commands::{PhysicsCommand, boolean, id_arg, number};
use crate::{Command, Editor, Result};

type Args = Map<String, Value>;

/// An undoable Whitewater edit (`PhysicsCommand::Whitewater`).
#[derive(Clone, Debug, PartialEq)]
pub enum WhitewaterCommand {
    /// Adds one whitewater per liquid and selects the last.
    Add { liquids: Vec<u64> },
    Edit {
        items: Vec<u64>,
        edit: WhitewaterEdit,
    },
}

const NOT_WHITEWATER: &str = "Select Whitewater items";
const NOT_LIQUID: &str = "Select the liquid to make whitewater from";

impl Editor {
    pub(crate) fn physics_whitewater(&mut self, cmd: WhitewaterCommand) -> Result<()> {
        match cmd {
            WhitewaterCommand::Add { liquids } => self.add_whitewaters(liquids),
            WhitewaterCommand::Edit { items, edit } => {
                edit.check()?;
                if let WhitewaterEdit::Source(id) = edit
                    && !self.scene.item(id).is_some_and(|i| i.can_make_whitewater())
                {
                    return Err("The liquid must be a material body of type Liquid".into());
                }
                let items: Vec<u64> = items
                    .into_iter()
                    .filter(|&id| self.scene.item(id).is_some_and(|i| i.is_whitewater()))
                    .collect();
                if items.is_empty() {
                    return Err(NOT_WHITEWATER.into());
                }
                let before = self.scene.clone();
                for id in items {
                    if let Some(w) = self.scene.item_mut(id).and_then(|i| i.whitewater_mut()) {
                        edit.apply(w);
                    }
                }
                self.record(edit.label().into(), before);
                Ok(())
            }
        }
    }

    fn add_whitewaters(&mut self, liquids: Vec<u64>) -> Result<()> {
        let liquids: Vec<u64> = liquids
            .into_iter()
            .filter(|&id| self.scene.item(id).is_some_and(|i| i.can_make_whitewater()))
            .collect();
        if liquids.is_empty() {
            return Err(NOT_LIQUID.into());
        }
        let before = self.scene.clone();
        let mut added = Vec::new();
        for id in liquids {
            match self.scene.add_whitewater(id) {
                Ok(new) => added.push(new),
                Err(e) => {
                    self.scene = before;
                    return Err(e);
                }
            }
        }
        self.scene.select_item(added.last().copied());
        self.record("Add Whitewater".into(), before);
        Ok(())
    }
}

fn items_arg(e: &Editor, a: &Args) -> Result<Vec<u64>> {
    match id_arg(a, "item")? {
        Some(id) if e.scene.item(id).is_some() => Ok(vec![id]),
        Some(id) => Err(format!("There is no item {id}")),
        None => Ok(e.scene.picked_items()),
    }
}

fn whole(a: &Args) -> Result<u32> {
    let v = number(a)?;
    if v.fract() != 0.0 || !(0.0..=f64::from(u32::MAX)).contains(&v) {
        return Err("value is a whole number".into());
    }
    Ok(v as u32)
}

/// `operandi.physics.whitewater.set attr:<name> value:<v>`'s edit.
fn whitewater_edit(a: &Args) -> Result<WhitewaterEdit> {
    let attr = a
        .get("attr")
        .and_then(Value::as_str)
        .ok_or("attr names the setting")?;
    if let Some(edit) = crate::physics_point_values::ColorEdit::from_command(attr, a.get("value")) {
        return edit.map(WhitewaterEdit::Color);
    }
    Ok(match attr {
        "source" => {
            let v = number(a)?;
            if v.fract() != 0.0 || v <= 0.0 {
                return Err("value is an item id".into());
            }
            WhitewaterEdit::Source(v as u64)
        }
        "enable" => WhitewaterEdit::Enabled(boolean(a)?),
        "waveCrestRate" => WhitewaterEdit::WaveCrestRate(number(a)?),
        "trappedAirRate" => WhitewaterEdit::TrappedAirRate(number(a)?),
        "waveCrestFrom" => WhitewaterEdit::WaveCrestFrom(number(a)?),
        "waveCrestTo" => WhitewaterEdit::WaveCrestTo(number(a)?),
        "trappedAirFrom" => WhitewaterEdit::TrappedAirFrom(number(a)?),
        "trappedAirTo" => WhitewaterEdit::TrappedAirTo(number(a)?),
        "speedFrom" => WhitewaterEdit::SpeedFrom(number(a)?),
        "speedTo" => WhitewaterEdit::SpeedTo(number(a)?),
        "foamLifetimeFrom" => WhitewaterEdit::FoamLifetimeFrom(number(a)?),
        "foamLifetimeTo" => WhitewaterEdit::FoamLifetimeTo(number(a)?),
        "buoyancy" => WhitewaterEdit::Buoyancy(number(a)?),
        "bubbleDrag" => WhitewaterEdit::BubbleDrag(number(a)?),
        "sprayDrag" => WhitewaterEdit::SprayDrag(number(a)?),
        "maxParticles" => WhitewaterEdit::MaxParticles(whole(a)?),
        "seed" => WhitewaterEdit::Seed(whole(a)?),
        "size" => WhitewaterEdit::Size(number(a)?),
        "sizeRandom" => WhitewaterEdit::SizeRandom(number(a)?),
        "showSpray" => WhitewaterEdit::Show(0, boolean(a)?),
        "showFoam" => WhitewaterEdit::Show(1, boolean(a)?),
        "showBubbles" => WhitewaterEdit::Show(2, boolean(a)?),
        other => return Err(format!("Unknown whitewater setting {other}")),
    })
}

/// The handler of `operandi.physics.whitewater.*`.
pub fn run(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    let cmd = match name {
        "operandi.physics.whitewater.add" => WhitewaterCommand::Add {
            liquids: items_arg(e, a)?,
        },
        "operandi.physics.whitewater.set" => WhitewaterCommand::Edit {
            items: items_arg(e, a)?,
            edit: whitewater_edit(a)?,
        },
        _ => return Err(format!("Unknown physics command {name}")),
    };
    Ok(Some(Command::Physics(PhysicsCommand::Whitewater(cmd))))
}

/// The Whitewater items for `operandi.physics.query`.
pub fn query(e: &Editor) -> Vec<Value> {
    e.scene
        .whitewaters()
        .map(|item| {
            let w = item.whitewater().expect("filtered");
            json!({
                "item": item.id,
                "name": item.name,
                "enable": w.enabled,
                "source": w.source,
                "waveCrestRate": w.wave_crest_rate,
                "trappedAirRate": w.trapped_air_rate,
                "waveCrestFrom": w.wave_crest_range[0],
                "waveCrestTo": w.wave_crest_range[1],
                "trappedAirFrom": w.trapped_air_range[0],
                "trappedAirTo": w.trapped_air_range[1],
                "speedFrom": w.speed_range[0],
                "speedTo": w.speed_range[1],
                "foamLifetimeFrom": w.foam_lifetime[0],
                "foamLifetimeTo": w.foam_lifetime[1],
                "buoyancy": w.buoyancy,
                "bubbleDrag": w.bubble_drag,
                "sprayDrag": w.spray_drag,
                "maxParticles": w.max_particles,
                "seed": w.seed,
                "size": w.size,
                "sizeRandom": w.size_random,
                "showSpray": w.shown[0],
                "showFoam": w.shown[1],
                "showBubbles": w.shown[2],
                "colorBy": w.color_by,
            })
        })
        .collect()
}
