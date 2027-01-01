//! The Screw op's hex heads and outer shells (`meshop_screw.rs`): the hex
//! head (ISO 4017) and hex flange head (ISO 4162), the outsides of hex,
//! thin, square, flange, nylon insert and acorn nuts, flat washers and the
//! spring lock washer.
//!
//! The hex head and the plain nut shell are ported from the author's own Modo
//! screw kit (`screw_hex.py`), contributed by its author (GitHub
//! #185); the other nuts and the spring washer are new. Each is a turned
//! profile swept around Y by rays: quads only, closed with the disc fill
//! where a profile reaches the axis.
use crate::screw_fill::{CapFill, disc_fill, grid_quads, ray_lengths};
use crate::screw_heads::{HeadMesh, Pts, even_angles, snap_to_rays};
use crate::screw_parts::{Part, Piece};
use crate::screw_uv::{CHART_HEAD, CHART_INSERT, CHART_NUT, CHART_WASHER};
use std::f64::consts::PI;

pub type P2 = (f64, f64);

/// Distance from the axis to a regular polygon with `sides` sides,
/// across flats `s`, at angle `theta` (corners at 0° and every
/// 360° / sides).
pub fn polygon_radius(s: f64, theta: f64, sides: usize) -> f64 {
    let seg = 2. * PI / sides as f64;
    let a = theta.rem_euclid(seg) - 0.5 * seg;
    0.5 * s / a.cos()
}

fn hex_radius(s: f64, theta: f64) -> f64 {
    polygon_radius(s, theta, 6)
}

/// The fillet at the shank: from the bore (`hole_r`) out onto the seat.
pub fn fillet(hole_r: f64, rf: f64) -> Vec<P2> {
    (0..5)
        .map(|q| {
            let a = 0.5 * PI * q as f64 / 4.;
            (hole_r + rf - rf * a.cos(), -rf + rf * a.sin())
        })
        .collect()
}

/// Rays (r, y) at their angles into points and quads (tagged by
/// `tag(station)`), with each station's length for the UVs.
pub fn sweep(
    rays: &[(Vec<P2>, Vec<f64>)],
    tag: &dyn Fn(usize) -> (Piece, u16),
) -> (Part, Vec<Vec<u32>>) {
    let mut pts = Pts::default();
    let mut grid = Vec::with_capacity(rays.len());
    let mut lengths = Vec::with_capacity(rays.len());
    for (st, th) in rays {
        lengths.push(ray_lengths(st));
        grid.push(
            st.iter()
                .zip(th)
                .map(|(&(r, y), &t)| pts.add(r, y, t))
                .collect::<Vec<u32>>(),
        );
    }
    let mut part = Part {
        points: pts.points,
        ..Default::default()
    };
    grid_quads(&mut part, &grid, &lengths, false, tag);
    (part, grid)
}

/// A hex head's dimensions: across flats, height and, for a flange
/// head, the flange's diameter and thickness.
#[derive(Clone, Copy, Debug)]
pub struct HexHead {
    pub s: f64,
    pub k: f64,
    pub flange: Option<(f64, f64)>,
}

/// A hex head (ISO 4017, or ISO 4162 with its flange) with a 30° chamfer
/// on top, a small chamfer below and the fillet at the shank. `rays` even
/// rays at the shank; with SubD the rays beside each corner move onto its
/// support edges.
pub fn build_hex_head(
    h: HexHead,
    d: f64,
    hole_r: f64,
    rays: usize,
    subd: bool,
    fill: CapFill,
) -> HeadMesh {
    let (s, k) = (h.s, h.k);
    let rf = 0.06 * d;
    let cb = 0.02 * s; // bottom edge chamfer
    let r_t = 0.95 * 0.5 * s; // top chamfer circle, just inside the flats
    let t30 = 30f64.to_radians().tan();
    let sd = 0.012 * s;
    let even = even_angles(rays);
    let rim = if subd {
        let da = sd / (0.5 * s / (PI / 6.).cos());
        let targets: Vec<f64> = (0..6)
            .flat_map(|c| {
                let a = c as f64 * PI / 3.;
                [a - da, a + da]
            })
            .collect();
        snap_to_rays(rays, &targets)
    } else {
        even.clone()
    };
    let mut all = Vec::with_capacity(rays);
    for j in 0..rays {
        let th = rim[j];
        let rh = hex_radius(s, th);
        let y_c = k - (rh - r_t) * t30;
        let mut ray = fillet(hole_r, rf);
        let y_hex = match h.flange {
            Some((dc, c)) => {
                let ro = 0.5 * dc;
                let e = 0.08 * c;
                ray.push((0.5 * (hole_r + rf + ro), 0.));
                ray.extend([(ro - e, 0.), (ro, e), (ro, c - e), (ro - e, c)]);
                let y_b = c + (ro - rh) * 15f64.to_radians().tan();
                ray.push((rh, y_b));
                y_b
            }
            None => {
                ray.push((0.5 * (hole_r + rf + rh), 0.));
                if subd {
                    ray.push((rh - cb - sd, 0.));
                }
                ray.extend([(rh - cb, 0.), (rh, cb)]);
                cb
            }
        };
        if subd {
            ray.extend([(rh, y_hex + sd), (rh, y_c - sd)]);
        }
        ray.push((rh, y_c));
        if subd {
            let f = sd / (rh - r_t).hypot(k - y_c);
            ray.push((rh - (rh - r_t) * f, y_c + (k - y_c) * f));
            ray.push((r_t + (rh - r_t) * f, k - (k - y_c) * f));
        }
        ray.push((r_t, k));
        if subd {
            ray.push((r_t - sd, k));
        }
        // The fillet stays on the even angles so the head meets the
        // thread point for point.
        let angles: Vec<f64> = (0..ray.len())
            .map(|i| if i < 5 { even[j] } else { th })
            .collect();
        all.push((ray, angles));
    }
    let (mut part, grid) = sweep(&all, &|_| (Piece::Head, CHART_HEAD));
    let top: Vec<u32> = grid.iter().map(|g| g[g.len() - 1]).collect();
    for poly in disc_fill(&mut part, &top, &|_| k, fill, false, true) {
        part.push_poly(poly, None, Piece::Head, CHART_HEAD);
    }
    let ring: Vec<u32> = grid.iter().map(|g| g[0]).collect();
    let ring_y = ring
        .iter()
        .map(|&i| part.points[i as usize][1])
        .fold(f64::INFINITY, f64::min);
    HeadMesh {
        part,
        ring,
        seat: 0.,
        ring_y,
        top: vec![(r_t, k), (0., k)],
        band: Some((0.40 * r_t, 0.92 * r_t)),
        slot_half: None,
        notes: Vec::new(),
    }
}

/// The outside of a nut: what sits above the plain flanks.
#[derive(Clone, Copy, Debug)]
pub enum NutTop {
    /// Chamfered flanks up to the face at `m` (hex, thin, square nuts).
    Flat,
    /// A flange at the bottom: (diameter, thickness).
    Flange(f64, f64),
    /// A collar holding a nylon ring, up to `h`; the internal thread ends
    /// at `m`; `r_ins` is the ring's bore.
    Insert { h: f64, r_ins: f64 },
    /// A closed dome up to `h` (acorn nut); the thread stops at `t`.
    Dome { h: f64, t: f64 },
}

/// A nut's outside, with its top surface and marking band.
pub struct Shell {
    pub part: Part,
    pub top: Vec<P2>,
    pub band: P2,
}

/// A nut's outer skin: from the bottom countersink ring `r_c` (y = 0)
/// round to the top one (y = `m`, or `top`'s own end), with `sides`
/// flanks across `s`. One ray per thread segment (`n`), so the rings meet
/// the internal thread point for point.
#[allow(clippy::too_many_arguments)]
pub fn build_nut_shell(
    s: f64,
    m: f64,
    r_c: f64,
    n: usize,
    sides: usize,
    top: NutTop,
    subd: bool,
    fill: CapFill,
) -> Shell {
    let r_t = 0.95 * 0.5 * s;
    let t30 = 30f64.to_radians().tan();
    let sd = 0.012 * s;
    let angles = even_angles(n);
    let mut rays = Vec::with_capacity(n);
    let mut insert_from = None;
    for &th in &angles {
        let rh = polygon_radius(s, th, sides);
        let hc = (rh - r_t) * t30;
        let mut ray = vec![(r_c, 0.)];
        if subd {
            ray.push((r_c + sd, 0.));
        }
        let y_flank = match top {
            NutTop::Flange(dc, c) => {
                let ro = 0.5 * dc;
                let e = 0.08 * c;
                ray.push((0.5 * (r_c + ro), 0.));
                ray.extend([(ro - e, 0.), (ro, e), (ro, c - e), (ro - e, c)]);
                let y_b = c + (ro - rh) * 15f64.to_radians().tan();
                ray.push((rh, y_b));
                y_b
            }
            _ => {
                ray.push((0.5 * (r_c + r_t), 0.));
                if subd {
                    ray.push((r_t - sd, 0.));
                }
                ray.extend([(r_t, 0.), (rh, hc)]);
                hc
            }
        };
        if subd {
            ray.extend([(rh, y_flank + sd), (rh, m - hc - sd)]);
        }
        ray.push((rh, m - hc));
        ray.push((r_t, m));
        insert_from = nut_top_stations(&mut ray, top, s, m, r_c, subd, sd);
        rays.push((ray, vec![th]));
    }
    let rays: Vec<(Vec<P2>, Vec<f64>)> = rays
        .into_iter()
        .map(|(ray, th)| {
            let a = vec![th[0]; ray.len()];
            (ray, a)
        })
        .collect();
    let tag = |i: usize| match insert_from {
        Some(k) if i >= k => (Piece::Insert, CHART_INSERT),
        _ => (Piece::Nut, CHART_NUT),
    };
    let (mut part, grid) = sweep(&rays, &tag);
    if let NutTop::Dome { h, .. } = top {
        let last: Vec<u32> = grid.iter().map(|g| g[g.len() - 1]).collect();
        let (rd, y_n) = dome_shape(s, m, h);
        let dome = move |r: f64| y_n + (h - y_n) * (1. - (r / rd).powi(2)).max(0.).sqrt();
        for poly in disc_fill(&mut part, &last, &dome, fill, false, false) {
            part.push_poly(poly, None, Piece::Nut, CHART_NUT);
        }
    }
    let (top_line, band) = match top {
        NutTop::Insert { h, .. } => {
            let rc = 0.45 * s;
            (vec![(rc, h), (0.6 * rc, h)], (0.6 * rc, rc))
        }
        _ => (
            vec![(r_t, m), (r_c, m)],
            (r_c + 0.12 * (r_t - r_c), r_t - 0.08 * (r_t - r_c)),
        ),
    };
    Shell {
        part,
        top: top_line,
        band,
    }
}

/// An acorn nut's dome: its radius and where the round top starts (a
/// half sphere on a short neck, flatter when the nut is low).
fn dome_shape(s: f64, m: f64, h: f64) -> (f64, f64) {
    let rd = 0.5 * 0.92 * s;
    (rd, (h - rd).max(m))
}

/// The stations after the chamfer at the top face (`r_t`, `m`).
fn nut_top_stations(
    ray: &mut Vec<P2>,
    top: NutTop,
    s: f64,
    m: f64,
    r_c: f64,
    subd: bool,
    sd: f64,
) -> Option<usize> {
    match top {
        NutTop::Flat | NutTop::Flange(..) => {
            if subd {
                ray.push((ray[ray.len() - 1].0 - sd, m));
            }
            let r_t = ray[ray.len() - 1].0;
            ray.push((0.5 * (r_c + r_t), m));
            if subd {
                ray.push((r_c + sd, m));
            }
            ray.push((r_c, m));
            None
        }
        NutTop::Insert { h, r_ins } => {
            let rc = 0.45 * s; // the collar
            let rr = 0.12 * (h - m);
            ray.extend([
                (rc, m),
                (rc, h - rr),
                (rc - 0.3 * rr, h - 0.3 * rr),
                (rc - rr, h),
            ]);
            // The nylon ring's face, then its bore down to a ledge above
            // the thread.
            let ring_o = 0.5 * (rc + r_ins);
            ray.push((ring_o, h));
            let from = ray.len() - 1;
            ray.extend([(r_ins, h), (r_ins, m + 0.15 * (h - m)), (r_c, m)]);
            Some(from)
        }
        NutTop::Dome { h, .. } => {
            let (rd, y_n) = dome_shape(s, m, h);
            ray.extend([(rd, m), (rd, y_n)]);
            for q in 1..=3 {
                let a = 0.5 * PI * q as f64 / 5.;
                ray.push((rd * a.cos(), y_n + (h - y_n) * a.sin()));
            }
            None
        }
    }
}

/// A flat washer: inner edge slightly chamfered, outer edge rounded.
pub fn build_washer(d1: f64, d2: f64, h: f64, rays: usize, subd: bool) -> Shell {
    let (ri, ro) = (0.5 * d1, 0.5 * d2);
    let c = 0.08 * h;
    let rr = 0.25 * h;
    let sd = 0.04 * h;
    let mut prof = vec![(ri + c, 0.)];
    if subd {
        prof.push((ri + c + sd, 0.));
    }
    prof.push((0.5 * (ri + ro), 0.));
    for q in 0..4 {
        let a = -0.5 * PI + 0.5 * PI * q as f64 / 3.; // rounding, bottom outside
        prof.push((ro - rr + rr * a.cos(), rr + rr * a.sin()));
    }
    for q in 1..4 {
        let a = 0.5 * PI * q as f64 / 3.; // rounding, top outside
        prof.push((ro - rr + rr * a.cos(), h - rr + rr * a.sin()));
    }
    prof.push((0.5 * (ri + ro), h));
    if subd {
        prof.push((ri + c + sd, h));
    }
    prof.push((ri + c, h));
    prof.push((ri, h - c));
    if subd {
        prof.extend([(ri, h - c - sd), (ri, c + sd)]);
    }
    prof.push((ri, c));
    let mut pts = Pts::default();
    let lengths: Vec<Vec<f64>> = vec![ray_lengths(&prof); rays];
    let grid: Vec<Vec<u32>> = even_angles(rays)
        .iter()
        .map(|&th| prof.iter().map(|&(r, y)| pts.add(r, y, th)).collect())
        .collect();
    let mut part = Part {
        points: pts.points,
        ..Default::default()
    };
    grid_quads(&mut part, &grid, &lengths, true, &|_| {
        (Piece::Washer, CHART_WASHER)
    });
    Shell {
        part,
        top: vec![(ro - rr, h), (ri + c, h)],
        band: (ri + 0.15 * (ro - ri), ro - 0.2 * (ro - ri)),
    }
}

/// A spring lock washer (DIN 127 B): a rectangular section from `d1` to
/// `d2`, `t` thick, swept round once with a gap and rising by `t`.
pub fn build_spring_washer(d1: f64, d2: f64, t: f64, rays: usize) -> Part {
    let (ri, ro) = (0.5 * d1, 0.5 * d2);
    let e = 0.1 * t; // the section's small chamfers
    let sec: [P2; 8] = [
        (ri + e, 0.),
        (ro - e, 0.),
        (ro, e),
        (ro, t - e),
        (ro - e, t),
        (ri + e, t),
        (ri, t - e),
        (ri, e),
    ];
    let l = sec.len();
    let mut sl = ray_lengths(&sec);
    sl.push(sl[l - 1] + (sec[0].0 - sec[l - 1].0).hypot(sec[0].1 - sec[l - 1].1));
    let gap = (1.2 * t / (0.5 * (ri + ro))).min(0.5);
    let steps = rays.max(6);
    let (a0, span) = (0.5 * gap, 2. * PI - gap);
    let mut part = Part::default();
    let rings: Vec<Vec<u32>> = (0..=steps)
        .map(|q| {
            let f = q as f64 / steps as f64;
            let th = a0 + span * f;
            sec.iter()
                .map(|&(r, y)| {
                    part.points.push([r * th.cos(), y + t * f, -r * th.sin()]);
                    part.points.len() as u32 - 1
                })
                .collect()
        })
        .collect();
    for q in 0..steps {
        for i in 0..l {
            let i1 = (i + 1) % l;
            let poly = vec![rings[q][i], rings[q + 1][i], rings[q + 1][i1], rings[q][i1]];
            let s1 = sl[i + 1];
            let hints = [sl[i], sl[i], s1, s1];
            part.push_poly(poly, Some(&hints), Piece::Washer, CHART_WASHER);
        }
    }
    // The two cut ends: the chamfered section as three quads.
    for ring in [&rings[0], &rings[steps]] {
        for q in [[0, 1, 2, 7], [7, 2, 3, 6], [6, 3, 4, 5]] {
            let poly = q.iter().map(|&i| ring[i]).collect();
            part.push_poly(poly, None, Piece::Washer, CHART_WASHER);
        }
    }
    part
}
