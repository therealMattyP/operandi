//! The Screw op's toothed lock washer (`meshop_screw.rs`): DIN 6798 A,
//! external teeth, each tooth twisted about its own centre line so one
//! edge stands up and the other down.
//!
//! Built as a flat ring of three rings of points (bore, tooth root,
//! outline) on top and below, joined by quads; the outline has one gap
//! point and `k - 1` tooth points per tooth.
use crate::screw_parts::{Part, Piece};
use crate::screw_uv::CHART_WASHER;
use std::f64::consts::PI;

/// The solid band between the bore and the tooth root, as a share of the
/// washer's width.
const ROOT_SHARE: f64 = 0.4;
/// Where the gap between two teeth ends, as a share of the tooth height.
const GAP_SHARE: f64 = 0.12;
/// How far a tooth's edges rise and sink at its tip, in thicknesses.
const TWIST: f64 = 0.6;

/// The washer's points per tooth for `segments` around.
pub fn points_per_tooth(segments: usize, teeth: usize) -> usize {
    (segments / teeth.max(1)).max(3)
}

/// The toothed lock washer: bore `d1`, outside `d2`, thickness `s`, with
/// `teeth` teeth of `k` points each. Its lowest point is at y = 0.
pub fn build_tooth_washer(d1: f64, d2: f64, s: f64, teeth: usize, k: usize) -> Part {
    let (ri, ro) = (0.5 * d1, 0.5 * d2);
    let r_root = ri + ROOT_SHARE * (ro - ri);
    let r_gap = r_root + GAP_SHARE * (ro - r_root);
    let n = teeth * k;
    let lift = TWIST * s;
    let half = 0.5 * k as f64;
    let mut part = Part::default();
    let mut ring = |r_of: &dyn Fn(usize) -> f64, y: f64| -> Vec<u32> {
        (0..n)
            .map(|i| {
                let th = 2. * PI * i as f64 / n as f64;
                let r = r_of(i);
                let local = i % k;
                // -1 at the tooth's first point, +1 at its last.
                let c = if local == 0 {
                    0.
                } else {
                    (local as f64 - half) / (half - 1.).max(0.5)
                };
                let w = ((r - r_root) / (ro - r_root)).clamp(0., 1.);
                part.points.push([
                    r * th.cos(),
                    y + lift + lift * c.clamp(-1., 1.) * w,
                    -r * th.sin(),
                ]);
                part.points.len() as u32 - 1
            })
            .collect()
    };
    let outline = |i: usize| if i.is_multiple_of(k) { r_gap } else { ro };
    let rings: Vec<[Vec<u32>; 2]> = [&(|_| ri) as &dyn Fn(usize) -> f64, &|_| r_root, &outline]
        .iter()
        .map(|r_of| [ring(*r_of, s), ring(*r_of, 0.)])
        .collect();
    let quads = |a: &[u32], b: &[u32]| -> Vec<Vec<u32>> {
        (0..n)
            .map(|i| {
                let i1 = (i + 1) % n;
                vec![a[i], a[i1], b[i1], b[i]]
            })
            .collect()
    };
    let mut polys = Vec::new();
    // The top and the underside: bore to root, root to outline.
    for (bore, (root, outer)) in rings[0].iter().zip(rings[1].iter().zip(&rings[2])) {
        polys.extend(quads(bore, root));
        polys.extend(quads(root, outer));
    }
    polys.extend(quads(&rings[2][0], &rings[2][1]));
    polys.extend(quads(&rings[0][1], &rings[0][0]));
    for q in polys {
        part.push_poly(q, None, Piece::Washer, CHART_WASHER);
    }
    part
}
