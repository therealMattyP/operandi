//! Offset Cut (GitHub #928): a strip of even polygons along a seam, such as
//! the edges a Boolean leaves, so that seam can be bevelled cleanly. Our own
//! design; docs/notes has the measurements behind it.
//!
//! The strip is cut into the surface: its outer edge is a line that runs
//! beside the seam at the strip's width ([`rungs`]), the polygons it crosses
//! are cut along it, what lies between it and the seam goes, and clean
//! four-sided polygons take that place ([`cut`]). Everything a polygon or
//! point carries comes from the place on the old surface it now covers
//! ([`carry`]). Only polygons near the seam change.
mod carry;
mod cut;
mod rungs;
mod seam;
mod surface;

use crate::topology::edge_key;
use crate::{Mesh, Result};
use cut::{Shape, Trouble};
use rungs::TooClose;
pub use seam::OffsetCutSides;
use seam::{Seam, SeamOptions};
use std::collections::HashSet;
use surface::Surface;

pub(crate) const NAME: &str = "Offset Cut";
/// The narrowest strip, in metres.
pub const MIN_WIDTH: f64 = 1e-6;
/// The most rows of polygons across the strip.
pub const MAX_ROWS: u32 = 32;

#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct OffsetCutSettings {
    /// How far the strip reaches from the seam on each side, along the
    /// surface.
    pub width: f64,
    pub sides: OffsetCutSides,
    /// One Side only: the strip goes on the other side.
    pub flip: bool,
    /// Space the seam's points evenly where it curves. Both Sides only.
    pub even_points: bool,
    /// How many polygons the strip is across, from the seam to its edge.
    pub rows: u32,
}

impl Default for OffsetCutSettings {
    fn default() -> Self {
        Self {
            width: 0.,
            sides: OffsetCutSides::Both,
            flip: false,
            even_points: true,
            rows: 1,
        }
    }
}

/// A mesh with a strip cut along its seam.
pub struct OffsetCut {
    pub mesh: Mesh,
    /// The seam's edges, ready to bevel.
    pub seam: Vec<(u32, u32)>,
    /// The strip's polygons.
    pub strip: Vec<u32>,
    /// How wide the strip is where it had to be narrowest: the width asked
    /// for, unless the seam is close to another part of itself or to a
    /// sharp edge.
    pub narrowest: f64,
}

/// The strip counts as narrowed below this share of its width; rounding a
/// curve takes a little off anyway.
const NARROWED: f64 = 0.95;

impl OffsetCut {
    /// How wide the strip is at its narrowest, if that is less than the
    /// `width` asked for.
    pub fn narrowed(&self, width: f64) -> Option<f64> {
        (self.narrowest < NARROWED * width).then_some(self.narrowest)
    }
}

/// Goes at narrowing the strip where it runs into itself.
const TRIES: usize = 12;
/// How much narrower the strip gets there each time.
const GIVE_WAY: f64 = 0.7;
const TOO_WIDE: &str = "The strip is too wide for this seam: parts of it would run into each other. Use a smaller Width";

/// Cut a strip along `edges`. A width of 0 changes nothing.
pub fn offset_cut(
    mesh: &Mesh,
    edges: &[(u32, u32)],
    settings: &OffsetCutSettings,
) -> Result<OffsetCut> {
    let edges = seam_edges(mesh, edges)?;
    let width = settings.width;
    if !width.is_finite() || width < 0. {
        return Err("Width must be zero or more".into());
    }
    if width < MIN_WIDTH {
        return Ok(OffsetCut {
            mesh: mesh.clone(),
            seam: edges,
            strip: Vec::new(),
            narrowest: width,
        });
    }
    let surface = Surface::new(mesh, edges.iter().copied().collect());
    // Spaced evenly the seam cuts its own corners a little; where a sharp
    // edge is nearer than that, only its own points leave room.
    let even = settings.even_points && settings.sides == OffsetCutSides::Both;
    let first = with_points(&surface, &edges, settings, even);
    if even && first.is_err() {
        return with_points(&surface, &edges, settings, false).or(first);
    }
    first
}

fn with_points(
    surface: &Surface<'_>,
    edges: &[(u32, u32)],
    settings: &OffsetCutSettings,
    even: bool,
) -> Result<OffsetCut> {
    let width = settings.width;
    let options = SeamOptions {
        width,
        sides: settings.sides,
        flip: settings.flip,
        even,
    };
    let seam = Seam::new(surface, edges, &options)?;
    let mut widths: Vec<Vec<f64>> = (seam.loops.iter())
        .map(|way| vec![width; way.stops.len()])
        .collect();
    for _ in 0..TRIES {
        let close = match attempt(surface, &seam, settings, &mut widths) {
            Ok(out) => return Ok(out),
            Err(Trouble::TooClose(close)) => close,
            Err(Trouble::Other(why)) => return Err(format!("{why}. Try a smaller Width")),
        };
        if close.is_empty() {
            break;
        }
        // Give way where the strip ran into itself, and try again.
        for &(way, stop) in &close {
            widths[way][stop] *= GIVE_WAY;
            if widths[way][stop] < width * rungs::NARROWEST {
                return Err(TOO_WIDE.into());
            }
        }
        for (way, widths) in seam.loops.iter().zip(&mut widths) {
            rungs::ease(&seam, way, widths);
        }
    }
    Err(TOO_WIDE.into())
}

/// One go at the strip, `widths` wide at each stop of each loop.
fn attempt(
    surface: &Surface<'_>,
    seam: &Seam,
    settings: &OffsetCutSettings,
    widths: &mut [Vec<f64>],
) -> std::result::Result<OffsetCut, Trouble<cut::StopOf>> {
    let width = settings.width;
    let rows = settings.rows.clamp(1, MAX_ROWS);
    let mut loops = Vec::with_capacity(seam.loops.len());
    for (way, widths) in seam.loops.iter().zip(widths.iter_mut()) {
        let rungs = rungs::rungs(surface, seam, way, width, widths)?;
        let rungs = rungs.map_err(|TooClose| Trouble::TooClose(Vec::new()))?;
        loops.push((rungs, way.closed));
    }
    let ends = loops.iter().flat_map(|(rungs, _)| rungs).map(|r| r.need);
    let narrowest = (widths.iter().flatten().copied().chain(ends)).fold(width, f64::min);
    // Moving the ends of old edges onto the strip's corners gives the
    // cleanest polygons; where it doesn't work out, the strip gets corners
    // where they are.
    let cut = |join| {
        let cut = cut::cut(surface, seam, &loops, Shape { width, rows, join })?;
        carry::build(surface, seam, cut, narrowest).map_err(Trouble::Other)
    };
    cut(true).or_else(|_| cut(false))
}

/// The seam Offset Cut works on: the edges `selected`, or with none the
/// mesh's Boolean seam.
pub fn seam_of(mesh: &Mesh, selected: &[(u32, u32)]) -> Result<Vec<(u32, u32)>> {
    if !selected.is_empty() {
        return Ok(selected.to_vec());
    }
    crate::slicing::boolean_seam::boolean_seam(mesh)
        .map(|seam| seam.iter().copied().collect())
        .ok_or_else(|| "Select the seam's edges for Offset Cut, or run a Boolean first".into())
}

/// Whether a strip can go along `edges` at all, before it has a width.
pub fn check(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<()> {
    let edges = seam_edges(mesh, edges)?;
    let surface = Surface::new(mesh, HashSet::new());
    seam::half_edges(&surface, &edges)?;
    seam::no_spikes(&surface, &edges)
}

/// The seam's edges, low point first, each once and all in the mesh.
fn seam_edges(mesh: &Mesh, edges: &[(u32, u32)]) -> Result<Vec<(u32, u32)>> {
    let mut seen = HashSet::new();
    let mut out: Vec<(u32, u32)> = (edges.iter())
        .map(|&(a, b)| edge_key(a, b))
        .filter(|&e| seen.insert(e))
        .collect();
    if out.is_empty() {
        return Err("Select the seam's edges for Offset Cut".into());
    }
    let points = mesh.vertices.len() as u32;
    if out.iter().any(|&(_, b)| b >= points) {
        return Err("Offset Cut: missing edge".into());
    }
    out.sort_unstable();
    Ok(out)
}
