//! A mesh op's look at the scene over a window of earlier frames: the
//! frame times, its own item's world matrix at each, and the world
//! matrices or channel values of the items and channels it watches. No
//! script language in it: the Python Mesh Op's `history`
//! (meshop_python_history.rs) is one reader, and any other scripted op
//! can read the same.
//!
//! Sampling happens in `OpDef::scene_reads` ([`reads`]), through the
//! shared memo of the document posed at earlier times (pose_window.rs),
//! so the op re-runs whenever anything it watches changes at any time in
//! the window. The run gets the numbers back as `ctx.reads` and turns
//! them into a [`Sampled`] ([`decode`]).
//!
//! The reads: [item, frame ticks, fps, n, times (n), own matrices
//! (16 n), then per watched value a status and, when found, 16 n (item)
//! or n (channel) numbers]. Matrices are glam's column order.
use crate::anim::pose_window;
use crate::time_tick::Tick;
use crate::{Result, Scene};
use glam::DMat4;
use std::sync::Arc;

/// Where a watched value lives: an item by id or by name.
#[derive(Clone, Debug, PartialEq)]
pub enum ItemRef {
    Id(u64),
    Name(String),
}

/// What is watched.
#[derive(Clone, Debug, PartialEq)]
pub enum Watched {
    /// An item's world matrix.
    Item(ItemRef),
    /// One of an item's channels (`pos.X`, `rot.Z`, a user channel ...),
    /// read as `animation::read` does.
    Channel(ItemRef, String),
}

/// What to sample: how far back, and what besides the op's own item.
#[derive(Clone, Copy, Debug)]
pub struct Request<'a> {
    /// Seconds back (0 = now only).
    pub seconds: f64,
    pub watch: &'a [Watched],
}

/// Most frames in a window (4 s at 120 fps).
const MAX_FRAMES: f64 = 480.;
const HEAD: usize = 4;
const FOUND_ITEM: f64 = 1.;
const FOUND_CHANNEL: f64 = 2.;
const NO_ITEM: f64 = 0.;
const TWO_ITEMS: f64 = 3.;
const NO_CHANNEL: f64 = 4.;

/// Why a watched value has no samples.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Missing {
    /// No item has that id or name.
    NoItem,
    /// More than one item has that name.
    TwoItems,
    /// The item has no such channel (or it isn't a number at some time).
    NoChannel,
}

/// One watched value over the window, oldest first.
#[derive(Clone, Debug, PartialEq)]
pub enum Sample {
    /// World matrices, column order.
    Item(Vec<[f64; 16]>),
    Channel(Vec<f64>),
}

/// The window as the run gets it.
#[derive(Clone, Debug, PartialEq)]
pub struct Sampled {
    pub item: u64,
    /// One frame, in ticks (0 when the scene's rate is invalid).
    pub frame_ticks: i64,
    pub fps: f64,
    /// Seconds, oldest first, one frame apart; the last is now.
    pub times: Vec<f64>,
    /// The op's own item's world matrix at each time.
    pub own: Vec<[f64; 16]>,
    /// Per watched value, in the order asked.
    pub watched: Vec<std::result::Result<Sample, Missing>>,
}

/// The item `r` names in `scene`, or the status saying why there is none.
fn find(scene: &Scene, r: &ItemRef) -> std::result::Result<u64, f64> {
    match r {
        ItemRef::Id(id) => scene.item(*id).map(|i| i.id).ok_or(NO_ITEM),
        ItemRef::Name(name) => {
            let mut named = scene.items.iter().filter(|i| i.name == *name);
            match (named.next(), named.next()) {
                (Some(i), None) => Ok(i.id),
                (Some(_), Some(_)) => Err(TWO_ITEMS),
                _ => Err(NO_ITEM),
            }
        }
    }
}

fn world(scene: &Scene, item: u64) -> DMat4 {
    scene
        .world_matrix(item)
        .ok()
        .filter(|m| m.is_finite())
        .unwrap_or(DMat4::IDENTITY)
}

/// The reads for `item`'s op in `scene` (evaluated at its current time).
/// Without a request only the head (item, frame ticks, fps, 0), which is
/// all a step that keeps state between frames needs.
pub fn reads(scene: &Scene, item: u64, request: Option<&Request>) -> Vec<f64> {
    let rate = scene.time.rate;
    let fps = rate.as_f64();
    let valid = rate.is_valid() && fps.is_finite() && fps > 0.;
    let frame = if valid { rate.frame_duration().0 } else { 0 };
    let mut out = vec![item as f64, frame as f64, if valid { fps } else { 0. }, 0.];
    let Some(request) = request else {
        return out;
    };
    let current = scene.time.current;
    let steps = if valid && request.seconds.is_finite() {
        (request.seconds * fps - 1e-9).ceil().clamp(0., MAX_FRAMES) as i64
    } else {
        0
    };
    let earlier = pose_window::times_before(current, Tick(frame), steps);
    let (doc, shared) = pose_window::document(scene);
    let posed: Vec<Arc<Scene>> = if pose_window::animated(doc) {
        let generation = pose_window::generation(doc, shared);
        pose_window::poses(doc, &earlier, generation)
    } else {
        Vec::new()
    };
    // Every time's scene, oldest first: the poses, or (nothing animated)
    // the scene itself; now is always the scene being evaluated.
    let scenes: Vec<&Scene> = if posed.len() == earlier.len() {
        posed
            .iter()
            .map(|s| &**s)
            .chain(std::iter::once(scene))
            .collect()
    } else {
        vec![scene; earlier.len() + 1]
    };
    out[3] = scenes.len() as f64;
    out.extend(
        earlier
            .iter()
            .chain(std::iter::once(&current))
            .map(|t| t.seconds()),
    );
    for s in &scenes {
        out.extend(world(s, item).to_cols_array());
    }
    for w in request.watch {
        match w {
            Watched::Item(r) => match find(scene, r) {
                Ok(id) => {
                    out.push(FOUND_ITEM);
                    for s in &scenes {
                        out.extend(world(s, id).to_cols_array());
                    }
                }
                Err(status) => out.push(status),
            },
            Watched::Channel(r, channel) => match find(scene, r) {
                Ok(id) => {
                    let key = crate::animation::ChannelKey::new(id, channel);
                    let values: Option<Vec<f64>> = scenes
                        .iter()
                        .map(|s| crate::animation::read(s, &key).filter(|v| v.is_finite()))
                        .collect();
                    match values {
                        Some(v) => {
                            out.push(FOUND_CHANNEL);
                            out.extend(v);
                        }
                        None => out.push(NO_CHANNEL),
                    }
                }
                Err(status) => out.push(status),
            },
        }
    }
    out
}

/// The item and frame length (ticks) from the head of `reads`; zeros when
/// there are none.
pub fn op_frame(reads: &[f64]) -> (u64, i64) {
    (
        reads.first().copied().unwrap_or(0.) as u64,
        reads.get(1).copied().unwrap_or(0.) as i64,
    )
}

/// [`reads`] made with `watched` values back as a [`Sampled`].
pub fn decode(reads: &[f64], watched: usize) -> Result<Sampled> {
    let bad = || "the scene reads for the history window are incomplete".to_string();
    if reads.len() < HEAD {
        return Err(bad());
    }
    let (item, frame_ticks) = op_frame(reads);
    let n = reads[3] as usize;
    let mut at = HEAD;
    let mut take = |count: usize| -> Result<&[f64]> {
        let s = reads.get(at..at + count).ok_or_else(bad)?;
        at += count;
        Ok(s)
    };
    let matrices = |flat: &[f64]| -> Vec<[f64; 16]> { flat.as_chunks::<16>().0.to_vec() };
    let times = take(n)?.to_vec();
    let own = matrices(take(16 * n)?);
    let mut out = Vec::with_capacity(watched);
    for _ in 0..watched {
        let status = take(1)?[0];
        out.push(if status == FOUND_ITEM {
            Ok(Sample::Item(matrices(take(16 * n)?)))
        } else if status == FOUND_CHANNEL {
            Ok(Sample::Channel(take(n)?.to_vec()))
        } else if status == TWO_ITEMS {
            Err(Missing::TwoItems)
        } else if status == NO_CHANNEL {
            Err(Missing::NoChannel)
        } else {
            Err(Missing::NoItem)
        });
    }
    Ok(Sampled {
        item,
        frame_ticks,
        fps: reads[2],
        times,
        own,
        watched: out,
    })
}
