//! LXO import of the lists some Mesh Operations hold (LMO-112, 113): Loop
//! Slice's own places, saved with it or typed as text on an item that
//! drives them.
use super::mesh_op_selection_import::Picks;
use super::mesh_stack_import::Setting;
use super::phase1::{Extras, RawItem, Value};
use super::{Control, Reader, Report, Result};
use crate::meshops::meshop_loop_slice::LOOP_SLICE;
use std::collections::BTreeMap;

/// Loop Slice's list of places.
pub(super) const PLACES: &str = "array";
/// The graph of a setting driven by another item's.
const DRIVES: &str = "chanLinks";
/// The item that turns text into a list.
const FROM_TEXT: &str = "cmStringToArray";

/// The item that turns picks into a list, which every Bridge comes with.
const FROM_PICKS: &str = "cmRangeToArray";
const PICKS: &str = "range";
const BRIDGE: &str = "edge.bridge.item";

/// Whether items of type `kind` only make a list for a Mesh Operation.
pub(super) fn makes_list(kind: &str) -> bool {
    matches!(kind, FROM_TEXT | FROM_PICKS)
}

/// Lists the lists that don't reach a step: a Loop Slice names its own
/// ([`places`]), and an empty one on a Bridge does nothing (LMO-114).
pub(super) fn report(items: &BTreeMap<u32, RawItem>, extras: &Extras, report: &mut Report) {
    for link in extras.clinks.iter().filter(|link| link.graph == DRIVES) {
        let (Some(from), Some(to)) = (items.get(&link.from), items.get(&link.to)) else {
            continue;
        };
        let known = match (from.kind.as_str(), to.kind.as_str()) {
            (FROM_TEXT | FROM_PICKS, LOOP_SLICE) => link.to_channel == PLACES,
            (FROM_PICKS, BRIDGE) => {
                let block = from.blocks.get(PICKS);
                block.is_none_or(|block| {
                    let picks = extras.blocks.get(block);
                    matches!(picks, Some(Picks::Numbers(runs)) if runs.is_empty())
                })
            }
            _ => !makes_list(&from.kind),
        };
        if !known {
            report.omit(format!(
                "lists of numbers for setting “{}” of “{}” steps",
                link.to_channel, to.kind
            ));
        }
    }
}

/// Reads an `ARRY` chunk: its number and values, or `None` when it doesn't
/// hold plain numbers.
pub(super) fn read(r: &mut Reader<'_>, c: &mut Control<'_>) -> Result<Option<(u32, Vec<f64>)>> {
    /// Eight bytes that were FF in every list.
    const UNKNOWN: usize = 8;
    let number = r.u32()?;
    r.take(UNKNOWN)?;
    match r.string(c)?.as_str() {
        "*none*" => return Ok(Some((number, vec![]))),
        "float" => {}
        _ => return Ok(None),
    }
    let mut list = vec![];
    for value in r.chunks(true, c)? {
        if value.id != *b"ARVL" {
            return Ok(None);
        }
        c.charge(size_of::<f64>())?;
        list.push(Reader::new(value.data, value.offset).f32()?);
    }
    Ok(Some((number, list)))
}

/// What fills Loop Slice's list of places.
pub(super) enum Places {
    /// Nothing: Count and Mode place the slices.
    Empty,
    /// The places, as the text Loop Slice's Positions takes.
    Own(String),
    /// Something not measured.
    Unknown,
}

/// The places of the Loop Slice `item` (LMO-112). The file counts them from
/// the other end of the ring's edges.
pub(super) fn places(item: &RawItem, items: &BTreeMap<u32, RawItem>, extras: &Extras) -> Places {
    let mut drivers = extras
        .clinks
        .iter()
        .filter(|link| link.graph == DRIVES && link.to == item.id && link.to_channel == PLACES);
    let list = match drivers.next() {
        Some(driver) => match items.get(&driver.from).and_then(|from| typed(from, extras)) {
            Some(list) => list,
            None => return Places::Unknown,
        },
        None => {
            let number = item.lists.get(PLACES);
            let list = number.and_then(|number| extras.lists.get(number));
            list.cloned().unwrap_or_default()
        }
    };
    if list.is_empty() {
        return Places::Empty;
    }
    if !list.iter().all(|place| *place > 0. && *place < 1.) {
        return Places::Unknown;
    }
    let words: Vec<String> = list.iter().map(|place| percent(1. - place)).collect();
    Places::Own(words.join(" "))
}

/// The numbers typed on a text item that drives a list (LMO-113), when its
/// words are apart by spaces.
fn typed(item: &RawItem, extras: &Extras) -> Option<Vec<f64>> {
    if item.kind != FROM_TEXT {
        return None;
    }
    let text = |key| match Setting::read(&[item], extras, key)?.value {
        Value::Text(text) => Some(text.clone()),
        Value::Number(_) => None,
    };
    if text("separator")? != "word" {
        return None;
    }
    let words = text("string")?;
    words.split_whitespace().map(|w| w.parse().ok()).collect()
}

/// `fraction` in percent, without the noise a file's short numbers have.
fn percent(fraction: f64) -> String {
    /// The digits a 32-bit number keeps after the point here.
    const DIGITS: f64 = 1e4;
    ((fraction * 100. * DIGITS).round() / DIGITS).to_string()
}
