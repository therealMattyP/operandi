//! LXO import: action layers (`ACTN`, spec lxo-import-anim-rig-2026-11-24
//! LXA-01..05). Each layer is a list of records: an `ITEM` sub-chunk names
//! the item (its reference ID), then that item's `CHAN` records follow
//! until the next `ITEM`. A `CHAN` is the channel-name index, the type
//! word, the envelope index (0 when not keyed) and the value.
use super::phase1::Value;
use super::preset_items::{KeyTypes, gradient_tail_named};
use super::wire::{Chunk, Reader};
use super::{Control, Result};
use std::collections::BTreeMap;

/// In a record's type word: the layer lists the channel but doesn't hold
/// it, and the value is only a placeholder (measured, spec actors-actions
/// AF-10).
const PLACEHOLDER: u16 = 0x20;

/// One channel record of a layer.
#[derive(Clone, Debug)]
pub struct Record {
    /// The CHAN type word (LXA-04).
    pub ty: u16,
    /// The envelope it names, for a keyed channel (type bit 0x10).
    pub envelope: Option<u32>,
    pub value: Option<Value>,
}

/// How a gradient curve's keys join (LXP-B07: 0 curve, 1 linear,
/// 2 stepped), with its key and value types.
#[derive(Clone, Debug, Default)]
pub struct GradForm {
    pub interpolation: Option<u32>,
    pub types: Option<KeyTypes>,
}

/// AF-04: the layers of an action.
#[derive(Clone, Debug, Default)]
pub struct Laid {
    pub on: bool,
    /// Their numbers, the top one first.
    pub layers: Vec<u32>,
}

/// AF-04: what a layer of an action is like.
#[derive(Clone, Copy, Debug, Default)]
pub struct Over {
    /// Adds up, see `ACTIVE` and the others in `actor_import.rs`.
    pub flags: u32,
    pub replaces: bool,
    /// The number of the layer that lists what it is limited to.
    pub mask: Option<u32>,
}

/// One layer: records by item reference ID, then channel name.
#[derive(Clone, Debug, Default)]
pub struct Layer {
    /// The number in its header, which `PRNT` entries of other layers name.
    pub id: u32,
    /// The layers it builds on (`PRNT`), in file order. The edit layer's
    /// name the active actions before the scene layer (AF-03).
    pub parents: Vec<u32>,
    /// An action's own layers (`ACTL`, AF-04).
    pub laid: Option<Laid>,
    /// It is a layer of an action (`ALYR`, AF-04), not an action.
    pub over: Option<Over>,
    pub records: BTreeMap<u32, BTreeMap<String, Record>>,
    /// The channels it only lists, by item. In a mask they are what is
    /// masked (AF-04).
    pub listed: Vec<(u32, String)>,
    /// Gradient channels (`GRAD`): item → channel → envelope (LXA-110).
    pub grads: BTreeMap<u32, BTreeMap<String, u32>>,
    /// The form of each curve in `grads`, under the same item and channel.
    pub grad_forms: BTreeMap<u32, BTreeMap<String, GradForm>>,
}

/// The three default layers (LXA-01; extra user layers are Q-LXA-11).
#[derive(Clone, Debug, Default)]
pub struct Actions {
    pub setup: Layer,
    /// Whether `setup` is the layer named "setup". Poses are setup-kind
    /// layers with their own names (AF-02); before the real one arrives,
    /// the first stands in for it (files whose setup layer has another
    /// name).
    pub setup_named: bool,
    /// The name of the pose now standing in as `setup`, if one is.
    pub setup_stand_in: Option<String>,
    /// Poses' layers, in file order.
    pub poses: Vec<PassLayer>,
    pub scene: Layer,
    pub edit: Layer,
    /// Layers of other kinds, not read (counted for the report).
    pub other: usize,
    /// Whether `scene` is the layer named "scene". Render passes are
    /// scene-kind layers with their own names (`02_Schwarz`); a file can
    /// list them before the real scene layer, which then replaces the pass
    /// read in its place.
    pub scene_named: bool,
    /// Render passes: scene-kind layers not named "scene", in file order
    /// (`render_pass_import.rs` reads them). A pass that stood in for the
    /// scene layer moves here when the real one arrives.
    pub passes: Vec<PassLayer>,
    /// The name of the pass now standing in as `scene`, if one is.
    pub stand_in: Option<String>,
}

/// One render pass's, action's or pose's layer: its name and its records. (The ID in
/// its header is the layer's own place, not the pass item's.)
#[derive(Clone, Debug, Default)]
pub struct PassLayer {
    pub name: String,
    pub layer: Layer,
}

/// Where the layer `name` of `kind` goes in `actions`; `None` for the kinds
/// that aren't read, which are counted.
fn place<'a>(actions: &'a mut Actions, kind: &str, name: String) -> Option<&'a mut Layer> {
    let layer = match kind {
        "setup" if name == "setup" => {
            if let Some(name) = actions.setup_stand_in.take() {
                let layer = std::mem::take(&mut actions.setup);
                actions.poses.push(PassLayer { name, layer });
            }
            actions.setup_named = true;
            &mut actions.setup
        }
        "setup" if !actions.setup_named && actions.setup_stand_in.is_none() => {
            actions.setup_stand_in = Some(name);
            &mut actions.setup
        }
        "setup" => {
            actions.poses.push(PassLayer {
                name,
                layer: Layer::default(),
            });
            let last = actions.poses.len() - 1;
            &mut actions.poses[last].layer
        }
        // The layer named "scene"; before it shows up, the first scene-kind
        // layer stands in (files whose scene layer has another name). A
        // pass that stood in becomes a pass again.
        "scene" if name == "scene" && !actions.scene_named => {
            let old = std::mem::take(&mut actions.scene);
            if let Some(name) = actions.stand_in.take() {
                actions.passes.push(PassLayer { name, layer: old });
            }
            actions.scene_named = true;
            &mut actions.scene
        }
        "scene" if !actions.scene_named && actions.scene.records.is_empty() => {
            actions.stand_in = Some(name);
            &mut actions.scene
        }
        "scene" if name != "scene" => {
            actions.passes.push(PassLayer {
                name,
                layer: Layer::default(),
            });
            let last = actions.passes.len() - 1;
            &mut actions.passes[last].layer
        }
        "scene" => {
            actions.other += 1;
            return None;
        }
        "edit" => &mut actions.edit,
        _ => {
            actions.other += 1;
            return None;
        }
    };
    Some(layer)
}

/// An action's layers (`ACTL`, AF-04).
fn read_laid(s: &mut Reader<'_>, c: &mut Control<'_>) -> Result<Laid> {
    let on = s.u32()? != 0;
    // The count: the numbers after it say the same.
    s.u32()?;
    let mut layers = Vec::new();
    while !s.done() {
        c.charge(size_of::<u32>())?;
        layers.push(s.u32()?);
    }
    Ok(Laid { on, layers })
}

/// What a layer of an action is like (`ALYR`, AF-04).
fn read_over(s: &mut Reader<'_>) -> Result<Over> {
    // The action's own number: its `ACTL` names this layer.
    s.u32()?;
    let (flags, kind, masked, mask) = (s.u32()?, s.u32()?, s.u32()?, s.u32()?);
    Ok(Over {
        flags,
        replaces: kind != 0,
        mask: (masked != 0).then_some(mask),
    })
}

/// Reads one `ACTN` chunk into `actions`; returns how many of its text
/// records weren't UTF-8.
pub(super) fn read(
    ch: &Chunk<'_>,
    names: &[String],
    actions: &mut Actions,
    c: &mut Control<'_>,
) -> Result<usize> {
    let mut r = Reader::new(ch.data, ch.offset);
    let (name, a) = r.text(c)?;
    let (kind, b) = r.text(c)?;
    let mut not_utf8 = usize::from(a || b);
    let id = r.u32()?;
    // A render pass lists every channel its group carries, also the ones it
    // leaves alone.
    let lists_all = kind == "scene" && name != "scene";
    let Some(layer) = place(actions, &kind, name) else {
        return Ok(not_utf8);
    };
    layer.id = id;
    let mut owner: Option<u32> = None;
    for sub in r.chunks(true, c)? {
        let mut s = Reader::new(sub.data, sub.offset);
        match &sub.id {
            b"ITEM" => owner = Some(s.u32()?),
            b"CHAN" => {
                let Some(item) = owner else {
                    continue;
                };
                c.charge(96)?;
                let index = s.vx()? as usize;
                let ty = s.u16()?;
                let envelope = s.vx()?;
                if lists_all && ty & PLACEHOLDER != 0 {
                    if let Some(name) = names.get(index) {
                        c.charge(name.len())?;
                        layer.listed.push((item, name.clone()));
                    }
                    continue;
                }
                let value = if s.done() {
                    None
                } else {
                    match ty & 0xf {
                        1 => Some(Value::Number(s.u32()? as i32 as f64)),
                        2 => Some(Value::Number(s.f32()?)),
                        3 => {
                            let (text, bad) = s.text(c)?;
                            not_utf8 += usize::from(bad);
                            Some(Value::Text(text))
                        }
                        _ => None,
                    }
                };
                let Some(name) = names.get(index) else {
                    continue;
                };
                // The same name can be repeated by any number of records.
                c.charge(name.len())?;
                layer.records.entry(item).or_default().insert(
                    name.clone(),
                    Record {
                        ty,
                        envelope: (ty & 0x10 != 0).then_some(envelope),
                        value,
                    },
                );
            }
            b"GRAD" => {
                let Some(item) = owner else {
                    continue;
                };
                let index = s.vx()? as usize;
                let envelope = s.vx()?;
                let (interpolation, types, own_name) = gradient_tail_named(&mut s, true, c)
                    .map_or((None, None, String::new()), |(f, t, n)| (Some(f), t, n));
                // LXP-B07a: the record's own name counts when its index is 0.
                let name = if index == 0 && !own_name.is_empty() {
                    Some(&own_name)
                } else {
                    names.get(index)
                };
                if let Some(name) = name {
                    c.charge(name.len() + size_of::<GradForm>())?;
                    let grads = layer.grads.entry(item).or_default();
                    grads.insert(name.clone(), envelope);
                    let form = GradForm {
                        interpolation,
                        types,
                    };
                    let forms = layer.grad_forms.entry(item).or_default();
                    forms.insert(name.clone(), form);
                }
            }
            b"PRNT" => {
                c.charge(size_of::<u32>())?;
                layer.parents.push(s.u32()?);
            }
            b"ACTL" => layer.laid = Some(read_laid(&mut s, c)?),
            b"ALYR" => layer.over = Some(read_over(&mut s)?),
            // CHNS (strings) and others carry nothing the import reads.
            _ => {}
        }
    }
    Ok(not_utf8)
}
