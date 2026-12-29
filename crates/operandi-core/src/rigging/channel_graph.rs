//! Which channel feeds which through the rig's links and modifiers, looked
//! up by channel. The loop check (RG-02) and the evaluation order both ask
//! "who writes this channel?" for every piece; going through all pieces
//! each time made a chain of a hundred linked items take seconds.
use super::rig_eval::{channel_piece, inputs, output};
use crate::Scene;
use crate::animation::ChannelKey;
use crate::rig::Piece;
use std::collections::{HashMap, HashSet};

pub(super) struct ChannelGraph {
    /// Each written channel, with every channel its writers read.
    reads: HashMap<ChannelKey, Vec<ChannelKey>>,
    /// The written channels on a loop or fed by one: all that is left once
    /// the channels nothing written feeds are taken off, again and again.
    unsettled: HashSet<ChannelKey>,
}

impl ChannelGraph {
    /// The graph of the enabled links and modifiers among `pieces`.
    pub(super) fn new(pieces: &[Piece]) -> Self {
        let mut reads: HashMap<ChannelKey, Vec<ChannelKey>> = HashMap::new();
        for p in pieces
            .iter()
            .filter(|p| channel_piece(p) && p.flag("enable"))
        {
            if let Some(out) = output(p) {
                reads.entry(out).or_default().extend(inputs(p));
            }
        }
        let unsettled = unsettled(&reads);
        Self { reads, unsettled }
    }

    /// Whether `piece`'s output feeds back into its own inputs.
    pub(super) fn loops(&self, piece: &Piece) -> bool {
        let Some(out) = output(piece).filter(|out| self.unsettled.contains(out)) else {
            return false;
        };
        let mut seen = HashSet::new();
        let mut stack = inputs(piece);
        while let Some(k) = stack.pop() {
            if k == out {
                return true;
            }
            if !self.unsettled.contains(&k) || seen.contains(&k) {
                continue;
            }
            stack.extend(self.reads[&k].iter().cloned());
            seen.insert(k);
        }
        false
    }
}

fn unsettled(reads: &HashMap<ChannelKey, Vec<ChannelKey>>) -> HashSet<ChannelKey> {
    // How many written channels each one still waits for, and who waits.
    let mut waits: HashMap<&ChannelKey, usize> = HashMap::new();
    let mut readers: HashMap<&ChannelKey, Vec<&ChannelKey>> = HashMap::new();
    for (out, from) in reads {
        let written = from.iter().filter(|k| reads.contains_key(k));
        let mut count = 0;
        for k in written {
            readers.entry(k).or_default().push(out);
            count += 1;
        }
        waits.insert(out, count);
    }
    let mut ready: Vec<&ChannelKey> = waits
        .iter()
        .filter(|(_, n)| **n == 0)
        .map(|(k, _)| *k)
        .collect();
    while let Some(k) = ready.pop() {
        waits.remove(k);
        for reader in readers.remove(k).unwrap_or_default() {
            if let Some(n) = waits.get_mut(reader) {
                *n -= 1;
                if *n == 0 {
                    ready.push(reader);
                }
            }
        }
    }
    waits.into_keys().cloned().collect()
}

/// The order to evaluate `pieces` in: each after every piece that writes
/// one of its inputs, else as they come. A `world.*` or `local.*` input
/// (RG-63) also waits for the pieces that move the item it is read from.
pub(super) fn evaluation_order(scene: &Scene, pieces: &[&Piece]) -> Vec<usize> {
    let mut writers = Writers::default();
    for (i, p) in pieces.iter().enumerate() {
        if let Some(out) = output(p) {
            if moves(&out) {
                writers.moving.entry(out.item).or_default().push(i);
            }
            writers.channel.entry(out).or_default().push(i);
        }
    }
    let mut order = Vec::with_capacity(pieces.len());
    let mut seen = vec![false; pieces.len()];
    for i in 0..pieces.len() {
        visit(i, scene, pieces, &writers, &mut seen, &mut order);
    }
    order
}

/// Which pieces write each channel, and which move each item.
#[derive(Default)]
struct Writers {
    channel: HashMap<ChannelKey, Vec<usize>>,
    moving: HashMap<u64, Vec<usize>>,
}

/// Whether writing `key` changes its item's matrix.
fn moves(key: &ChannelKey) -> bool {
    key.transform_part().is_some() || crate::rig::pivot_part(&key.channel).is_some()
}

/// The items whose placement the matrix channel `key` reads: the item
/// itself, and for `world.*` everything above it and the targets they aim
/// at. Empty for any other channel.
fn placed_by(scene: &Scene, key: &ChannelKey) -> Vec<u64> {
    if key.channel.starts_with("local.") {
        return vec![key.item];
    }
    let mut out = Vec::new();
    if !key.channel.starts_with("world.") {
        return out;
    }
    let mut next = vec![key.item];
    while let Some(id) = next.pop() {
        if out.contains(&id) {
            continue;
        }
        out.push(id);
        if let Some(item) = scene.item(id) {
            next.extend(item.parent);
            let target = item.common.target.as_ref().filter(|t| t.enable);
            next.extend(target.map(|t| t.item));
        }
    }
    out
}

fn visit(
    i: usize,
    scene: &Scene,
    pieces: &[&Piece],
    writers: &Writers,
    seen: &mut [bool],
    order: &mut Vec<usize>,
) {
    if std::mem::replace(&mut seen[i], true) {
        return;
    }
    for input in inputs(pieces[i]) {
        for &j in writers.channel.get(&input).into_iter().flatten() {
            visit(j, scene, pieces, writers, seen, order);
        }
        for id in placed_by(scene, &input) {
            for &j in writers.moving.get(&id).into_iter().flatten() {
                visit(j, scene, pieces, writers, seen, order);
            }
        }
    }
    order.push(i);
}

#[cfg(test)]
#[path = "channel_graph_tests.rs"]
mod tests;
