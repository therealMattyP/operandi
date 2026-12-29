//! `operandi.actionLayer.*`: every edit of action layers as a named command
//! (AL-01..24, AA-51).
use super::commands::{Args, action_id, flag, id, items, members, name_arg, text};
use super::{Chosen, Layer, Masked};
use crate::anim::curve_mix::LayerKind;
use crate::animation::ChannelKey;
use crate::{Command, Editor, Result};
use std::collections::BTreeSet;

fn layer_id(e: &Editor, a: &Args) -> Result<u64> {
    e.scene.layer_or_active(id(a, "layer")?).map(|x| x.2.id)
}

/// The selected (or given) items or channels.
fn chosen(e: &Editor, a: &Args) -> Result<Chosen> {
    let (items, channels) = members(e, a, false)?;
    Ok(Chosen { items, channels })
}

/// `on:`, else the other of what `now` reads.
fn switch(e: &Editor, a: &Args, layer: u64, now: impl Fn(&Layer) -> bool) -> Result<bool> {
    let given = flag(a, "on")?;
    let layer = e.scene.layer_or_active(Some(layer))?.2;
    Ok(given.unwrap_or(!now(layer)))
}

/// Selects `items`, or `channels` with `as:channels` (AL-11).
fn select(
    e: &mut Editor,
    a: &Args,
    items: BTreeSet<u64>,
    channels: BTreeSet<ChannelKey>,
) -> Result<Option<Command>> {
    match text(a, "as").unwrap_or("items") {
        "items" => {
            let all: BTreeSet<u64> = items
                .into_iter()
                .chain(channels.iter().map(|k| k.item))
                .collect();
            if all.is_empty() {
                return Err("The layer has nothing to select".into());
            }
            Ok(Some(Command::SelectItems(all.into_iter().collect())))
        }
        "channels" => {
            let animated = e.scene.animation.channels.keys();
            let of_items = animated.filter(|k| items.contains(&k.item)).cloned();
            let all: Vec<ChannelKey> = channels
                .iter()
                .cloned()
                .chain(of_items.filter(|k| !channels.contains(k)))
                .collect();
            if all.is_empty() {
                return Err("The layer has nothing to select".into());
            }
            e.select_channels(&all, false);
            Ok(None)
        }
        other => Err(format!("as is items or channels, not \"{other}\"")),
    }
}

/// The handler of every `operandi.actionLayer.*` line.
pub fn run_layer(e: &mut Editor, name: &str, a: &Args) -> Result<Option<Command>> {
    match name {
        "operandi.actionLayer.new" => {
            let word = text(a, "type").unwrap_or("additive");
            let kind = LayerKind::parse(word)
                .ok_or_else(|| format!("type is additive or override, not \"{word}\""))?;
            e.new_layer(kind, text(a, "name"))?;
        }
        "operandi.actionLayer.activate" => {
            let id = id(a, "layer")?.ok_or("Give layer: an id")?;
            e.activate_layer(id)?;
        }
        "operandi.actionLayer.rename" => e.rename_layer(layer_id(e, a)?, name_arg(a)?)?,
        "operandi.actionLayer.duplicate" => {
            e.duplicate_layer(layer_id(e, a)?)?;
        }
        "operandi.actionLayer.delete" => e.delete_layer(layer_id(e, a)?)?,
        "operandi.actionLayer.mute" => {
            let id = layer_id(e, a)?;
            e.mute_layer(id, switch(e, a, id, |l| l.muted)?)?;
        }
        "operandi.actionLayer.lock" => {
            let id = layer_id(e, a)?;
            e.lock_layer(id, switch(e, a, id, |l| l.locked)?)?;
        }
        "operandi.actionLayer.solo" => {
            let id = layer_id(e, a)?;
            let now = e.scene.layer_or_active(Some(id))?.1.solo == Some(id);
            e.solo_layer(id, flag(a, "on")?.unwrap_or(!now))?;
        }
        "operandi.actionLayer.enable" => {
            let id = action_id(e, a)?;
            let off = e.scene.action_or_active(Some(id))?.1.layers_off;
            e.enable_layers(id, flag(a, "on")?.unwrap_or(off))?;
        }
        "operandi.actionLayer.mask" => {
            let edited = match text(a, "edited").unwrap_or("keep") {
                "keep" => Masked::Keep,
                "clear" => Masked::Clear,
                other => return Err(format!("edited is keep or clear, not \"{other}\"")),
            };
            e.mask_layer(layer_id(e, a)?, &chosen(e, a)?, edited)?;
        }
        "operandi.actionLayer.clearMask" => e.clear_mask(layer_id(e, a)?)?,
        "operandi.actionLayer.clear" => {
            let whole = !a.contains_key("items") && !a.contains_key("channels");
            let chosen = match text(a, "from") {
                Some("all") => None,
                None if whole => None,
                _ => Some(chosen(e, a)?),
            };
            e.clear_layer(layer_id(e, a)?, chosen.as_ref())?;
        }
        "operandi.actionLayer.selectEdited" => {
            let layer = e.scene.layer_or_active(id(a, "layer")?)?.2;
            let edited = layer.values.keys().cloned().collect();
            return select(e, a, BTreeSet::new(), edited);
        }
        "operandi.actionLayer.selectMasked" => {
            let layer = e.scene.layer_or_active(id(a, "layer")?)?.2;
            let mask = layer.mask.clone().unwrap_or_default();
            return select(e, a, mask.items, mask.channels);
        }
        "operandi.actionLayer.bake" => match items(e, a)? {
            list if list.is_empty() => return Err("Select items first".into()),
            list => e.bake_layers(&list)?,
        },
        _ => return Err(format!("Unknown layer command {name}")),
    }
    Ok(None)
}
