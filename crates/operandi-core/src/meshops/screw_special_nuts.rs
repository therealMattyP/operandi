//! The Screw op's nuts that aren't only turned (`meshop_screw.rs`): the
//! wing nut (similar to DIN 315), the four-prong tee nut (similar to DIN
//! 1624) and the flat head blind rivet nut. Each is an internal thread
//! welded to a turned shell, like the other nuts; the wings and prongs
//! are pulled out of the shell's side (`screw_extrude.rs`), so the part
//! stays one closed body of quads.
use crate::screw_extrude::{Face, extrude_patch, remove_patch, window_angles};
use crate::screw_parts::{
    Catalog, Part, PartKind, Piece, ScrewError, ScrewParams, g, merge_exact, norm_label,
    segments_for,
};
use crate::screw_shells::{P2, sweep};
use crate::screw_thread::{BodySpec, Internal, build_iso_body};
use crate::screw_uv::CHART_NUT;
use std::f64::consts::PI;

/// The bore's countersink radius, in thread diameters (as the other nuts).
const COUNTERSINK: f64 = 0.54;
/// How much thinner a wing gets towards its tip.
const WING_TAPER: f64 = 0.25;
/// What is left of a prong's width at its tip.
const PRONG_TIP: f64 = 0.15;
/// Stations around a prong's bend.
const BEND_STATIONS: usize = 3;

pub fn is_special(kind: PartKind) -> bool {
    matches!(
        kind,
        PartKind::WingNut | PartKind::TeeNut | PartKind::RivetNut
    )
}

fn missing(what: &str, iso: &str) -> ScrewError {
    format!("The {what} isn't made in {iso}")
}

/// The internal thread from y = 0 to `top`, `n` points around, open at
/// both countersink rings (radius `COUNTERSINK` × d).
fn internal_thread(
    prm: &ScrewParams,
    d: f64,
    p: f64,
    top: f64,
    n: usize,
) -> Result<Part, ScrewError> {
    let mut s = BodySpec::new(d, p, 0., top, n);
    s.mode = prm.res.mode;
    s.flank_points = prm.res.flank_points.min(4);
    s.subd = prm.subd;
    s.internal = Some(Internal {
        r_lo: 0.5 * d - 0.5413 * p,
        r_hi: 0.5 * d + 0.03 * p,
        r_c: COUNTERSINK * d,
        tan_c: 60f64.to_radians().tan(),
    });
    Ok(build_iso_body(&s)?.part)
}

/// A shell from rays that all share one profile, each station at its own
/// angle (`angles[ray][station]`); returns the part and its grid.
fn turned_shell(profile: &[P2], angles: &[Vec<f64>]) -> (Part, Vec<Vec<u32>>) {
    let rays: Vec<(Vec<P2>, Vec<f64>)> = angles
        .iter()
        .map(|a| (profile.to_vec(), a.clone()))
        .collect();
    sweep(&rays, &|_| (Piece::Nut, CHART_NUT))
}

/// Even angles for every station.
fn even_rays(n: usize, stations: usize) -> Vec<Vec<f64>> {
    (0..n)
        .map(|j| vec![2. * PI * j as f64 / n as f64; stations])
        .collect()
}

/// Builds a wing, tee or rivet nut; returns the part, its height and its
/// designation.
pub fn build_special_nut(
    prm: &ScrewParams,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, String), ScrewError> {
    if !prm.marks.0.trim().is_empty() || !prm.marks.1.trim().is_empty() {
        warnings.push("This nut isn't marked".into());
    }
    let size = &cat.groessen[prm.iso];
    let (d, p) = (size.d * 1e-3, size.p * 1e-3);
    match prm.part {
        PartKind::WingNut => build_wing_nut(prm, cat, d, p),
        PartKind::TeeNut => build_tee_nut(prm, cat, d, p),
        _ => build_rivet_nut(prm, cat, d, p),
    }
}

/// A flat head blind rivet nut, open end: the thread in the lower half,
/// a plain bore above it up to the head.
fn build_rivet_nut(
    prm: &ScrewParams,
    cat: &Catalog,
    d: f64,
    p: f64,
) -> Result<(Part, f64, String), ScrewError> {
    let t = &cat.nietmuttern;
    let &[d2, d3, k, l] = t
        .masse_mm
        .get(prm.iso)
        .ok_or_else(|| missing("blind rivet nut", prm.iso))?;
    let (r2, r3, kk, ll) = (0.5e-3 * d2, 0.5e-3 * d3, 1e-3 * k, 1e-3 * l);
    let n = segments_for(prm.res.segments);
    let r_c = COUNTERSINK * d;
    let thread_top = 0.5 * ll;
    let mut mesh = internal_thread(prm, d, p, thread_top, n)?;
    let ch = 0.08 * (r2 - r_c);
    let e = 0.25 * kk;
    let profile = vec![
        (r_c, 0.),
        (0.5 * (r_c + r2), 0.),
        (r2 - ch, 0.),
        (r2, ch),
        (r2, ll - kk),
        (r3 - e, ll - kk),
        (r3, ll - kk + e),
        (r3, ll - e),
        (r3 - e, ll),
        (0.5 * (r_c + r3), ll),
        (r_c + ch, ll),
        (r_c, ll - ch),
        (r_c, thread_top),
    ];
    let (shell, _) = turned_shell(&profile, &even_rays(n, profile.len()));
    mesh.append(&shell, None, 0.);
    let dims = format!("d2 {} · dk {} · k {} · l {} mm", g(d2), g(d3), g(k), g(l));
    let label = format!(
        "{}  ·  Blind Rivet Nut {}  ·  {dims}",
        norm_label(&t.norm),
        prm.iso
    );
    Ok((merge_exact(mesh), ll, label))
}

/// A cubic Bézier in the (x, y) plane.
fn bezier(c: [P2; 4], t: f64) -> P2 {
    let u = 1. - t;
    let w = [u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t];
    (
        (0..4).map(|i| w[i] * c[i].0).sum(),
        (0..4).map(|i| w[i] * c[i].1).sum(),
    )
}

/// Lengths along `pts` from the first.
fn running_lengths(pts: &[P2]) -> Vec<f64> {
    let mut out = vec![0.; pts.len()];
    for i in 1..pts.len() {
        out[i] = out[i - 1] + (pts[i].0 - pts[i - 1].0).hypot(pts[i].1 - pts[i - 1].1);
    }
    out
}

/// A part-local frame for a feature at angle `psi` around Y: outwards,
/// up and along the turn.
#[derive(Clone, Copy)]
struct Frame {
    out: [f64; 3],
    side: [f64; 3],
}
impl Frame {
    fn at(psi: f64) -> Self {
        Frame {
            out: [psi.cos(), 0., -psi.sin()],
            side: [-psi.sin(), 0., -psi.cos()],
        }
    }
    fn world(&self, x: f64, y: f64, z: f64) -> [f64; 3] {
        [
            x * self.out[0] + z * self.side[0],
            y,
            x * self.out[2] + z * self.side[2],
        ]
    }
    /// (out, up, side) coordinates of a point.
    fn local(&self, q: [f64; 3]) -> (f64, f64, f64) {
        (
            q[0] * self.out[0] + q[2] * self.out[2],
            q[1],
            q[0] * self.side[0] + q[2] * self.side[2],
        )
    }
}

/// The wing's outline from its root to its tip: the bottom and top edge
/// as Bézier curves, the top one raised until the wing is `h` tall.
fn wing_curves(root: (P2, P2), half_span: f64, h: f64) -> ([P2; 4], [P2; 4]) {
    let ((r0, y0), (r1, y1)) = root;
    let w = half_span;
    let bottom = [
        (r0, y0),
        (r0 + 0.55 * (w - r0), y0),
        (w, y0 + 0.15 * h),
        (w, 0.5 * h),
    ];
    let y_end = 0.62 * h;
    // y(t) = c0 y1 + (c1 + c2) Y + c3 y_end: the lowest Y over t whose
    // curve reaches h is the one that just touches it.
    let mut lift = f64::INFINITY;
    for i in 1..64 {
        let t = i as f64 / 64.;
        let u = 1. - t;
        let (c0, c12, c3) = (u * u * u, 3. * u * t, t * t * t);
        lift = lift.min((h - c0 * y1 - c3 * y_end) / c12);
    }
    let top = [
        (r1, y1),
        (r1 + 0.12 * (w - r1), lift),
        (w, lift),
        (w, y_end),
    ];
    (bottom, top)
}

/// A wing nut: a tapered round hub with two rounded wings pulled out of
/// its side.
fn build_wing_nut(
    prm: &ScrewParams,
    cat: &Catalog,
    d: f64,
    p: f64,
) -> Result<(Part, f64, String), ScrewError> {
    let t = &cat.fluegelmuttern;
    let &[d1, d2, e, h, gw, m] = t
        .masse_mm
        .get(prm.iso)
        .ok_or_else(|| missing("wing nut", prm.iso))?;
    let (rb, rt, half_span) = (0.5e-3 * d1, 0.5e-3 * d2, 0.5e-3 * e);
    let (hh, gg, mm) = (1e-3 * h, 1e-3 * gw, 1e-3 * m);
    let n = segments_for(prm.res.segments);
    let r_c = COUNTERSINK * d;
    let mut mesh = internal_thread(prm, d, p, mm, n)?;
    let cb = 0.06 * mm;
    let rows = (n / 12).clamp(2, 6);
    let wall_r = |y: f64| rb + (rt - rb) * y / mm;
    let wall_y = |b: usize| cb + (mm - 2. * cb) * b as f64 / rows as f64;
    // Stations: bore ring, bottom face, the wall rows, top face, bore ring.
    let mut profile = vec![(r_c, 0.), (0.5 * (r_c + rb), 0.), (rb - cb, 0.)];
    let first_wall = profile.len();
    profile.extend((0..=rows).map(|b| (wall_r(wall_y(b)), wall_y(b))));
    profile.extend([(rt - cb, mm), (0.5 * (r_c + rt), mm), (r_c, mm)]);
    let ns = profile.len();
    let windowed = |i: usize| (2..ns - 2).contains(&i);
    let half = |i: usize| (0.5 * gg / profile[i].0).min(0.9).asin();
    let (mut angles, windows) =
        window_angles(n, &[0, n / 2], ns, half(first_wall + rows / 2), &half);
    let even = even_rays(n, ns);
    for (j, a) in angles.iter_mut().enumerate() {
        for i in (0..ns).filter(|&i| !windowed(i)) {
            a[i] = even[j][i];
        }
    }
    let (mut shell, grid) = turned_shell(&profile, &angles);
    let stations = (n / 4).clamp(4, 16);
    let root = (profile[first_wall], profile[first_wall + rows]);
    let (bottom, top) = wing_curves(root, half_span, hh);
    let ts: Vec<f64> = (0..=stations).map(|k| k as f64 / stations as f64).collect();
    let arc = |c: [P2; 4]| running_lengths(&ts.iter().map(|&t| bezier(c, t)).collect::<Vec<_>>());
    let arcs = [arc(bottom), arc(top)];
    for (w, &(first, width)) in windows.iter().enumerate() {
        let frame = Frame::at(if w == 0 { 0. } else { PI });
        let ids: Vec<Vec<u32>> = (0..=width)
            .map(|a| {
                (0..=rows)
                    .map(|b| grid[(first + a) % n][first_wall + b])
                    .collect()
            })
            .collect();
        remove_patch(&mut shell, &ids);
        let hub: Vec<Vec<(f64, f64, f64)>> = ids
            .iter()
            .map(|col| {
                col.iter()
                    .map(|&v| frame.local(shell.points[v as usize]))
                    .collect()
            })
            .collect();
        let pos = |k: usize, a: usize, b: usize| {
            let (x0, y0, z0) = hub[a][b];
            let tk = ts[k];
            let v = b as f64 / rows as f64;
            let (pb, pt) = (bezier(bottom, tk), bezier(top, tk));
            let x = pb.0 + v * (pt.0 - pb.0) + (x0 - wall_r(y0)) * (1. - tk).powi(2);
            let y = pb.1 + v * (pt.1 - pb.1);
            frame.world(x, y, z0 * (1. - WING_TAPER * tk))
        };
        let uv = |face: Face, k: usize, a: usize, b: usize| {
            let q = if k == 0 {
                let (x0, y0, z0) = hub[a][b];
                frame.world(x0, y0, z0)
            } else {
                pos(k, a, b)
            };
            let (x, y, z) = frame.local(q);
            match face {
                Face::Side(_) => [x, y],
                Face::Edge(e) => [arcs[e.min(1)][k], z],
                Face::Cap => {
                    let (pb, pt) = (bezier(bottom, 1.), bezier(top, 1.));
                    [z, b as f64 / rows as f64 * (pt.0 - pb.0).hypot(pt.1 - pb.1)]
                }
            }
        };
        extrude_patch(&mut shell, &ids, stations, &pos, &uv, Piece::Nut);
    }
    mesh.append(&shell, None, 0.);
    let dims = format!("e {} · h {} · m {} mm", g(e), g(h), g(m));
    let label = format!(
        "{}  ·  Wing Nut {}  ·  {dims}",
        norm_label(&t.norm),
        prm.iso
    );
    let height = mesh.points.iter().map(|q| q[1]).fold(0., f64::max);
    Ok((merge_exact(mesh), height, label))
}

/// A tee nut: a barrel under a thin flange with four prongs bent down
/// from the flange's rim.
fn build_tee_nut(
    prm: &ScrewParams,
    cat: &Catalog,
    d: f64,
    p: f64,
) -> Result<(Part, f64, String), ScrewError> {
    let t = &cat.einschlagmuttern;
    let &[df, db, h, tf, lp, wp] = t
        .masse_mm
        .get(prm.iso)
        .ok_or_else(|| missing("tee nut", prm.iso))?;
    let (rf, rb, hh, th) = (0.5e-3 * df, 0.5e-3 * db, 1e-3 * h, 1e-3 * tf);
    let (prong_len, prong_w) = (1e-3 * lp, 1e-3 * wp);
    // Four prongs on rays: a multiple of 12 around.
    let mut n = segments_for(prm.res.segments);
    if !n.is_multiple_of(4) {
        n *= 2;
    }
    let r_c = COUNTERSINK * d;
    let mut mesh = internal_thread(prm, d, p, hh, n)?;
    let cb = 0.08 * (rb - r_c);
    let y_f = hh - th;
    let profile = vec![
        (r_c, 0.),
        (rb - cb, 0.),
        (rb, cb),
        (rb, y_f),
        (0.5 * (rb + rf), y_f),
        (rf, y_f),
        (rf, hh),
        (0.5 * (r_c + rf), hh),
        (r_c, hh),
    ];
    let rim = 5; // the rim's lower station; the upper one follows
    let ns = profile.len();
    let half = |_: usize| (0.5 * prong_w / rf).min(0.9).asin();
    let centres = [0, n / 4, n / 2, 3 * n / 4];
    let (mut angles, windows) = window_angles(n, &centres, ns, half(rim), &half);
    let even = even_rays(n, ns);
    for (j, a) in angles.iter_mut().enumerate() {
        for i in (0..ns).filter(|&i| i != rim && i != rim + 1) {
            a[i] = even[j][i];
        }
    }
    let (mut shell, grid) = turned_shell(&profile, &angles);
    let straight = (n / 12).clamp(2, 6);
    let stations = BEND_STATIONS + straight;
    // The prong's centre line (out, up) and the direction across its
    // thickness, per station; the bend's centre line radius is the
    // flange's thickness.
    let rho = th;
    let path: Vec<(P2, P2, f64)> = (0..=stations)
        .map(|k| {
            if k <= BEND_STATIONS {
                let a = 0.5 * PI * k as f64 / BEND_STATIONS as f64;
                let c = (rf + rho * a.sin(), hh - 0.5 * th - rho * (1. - a.cos()));
                (c, (a.sin(), a.cos()), 1.)
            } else {
                let s = (k - BEND_STATIONS) as f64 / straight as f64;
                let c = (rf + rho, hh - 0.5 * th - rho - prong_len * s);
                (c, (1., 0.), 1. - (1. - PRONG_TIP) * s)
            }
        })
        .collect();
    let along = running_lengths(&path.iter().map(|q| q.0).collect::<Vec<_>>());
    for (w, &(first, width)) in windows.iter().enumerate() {
        let frame = Frame::at(0.5 * PI * w as f64);
        let ids: Vec<Vec<u32>> = (0..=width)
            .map(|a| (0..=1).map(|b| grid[(first + a) % n][rim + b]).collect())
            .collect();
        remove_patch(&mut shell, &ids);
        let hub: Vec<Vec<(f64, f64, f64)>> = ids
            .iter()
            .map(|col| {
                col.iter()
                    .map(|&v| frame.local(shell.points[v as usize]))
                    .collect()
            })
            .collect();
        let pos = |k: usize, a: usize, b: usize| {
            let (x0, _, z0) = hub[a][b];
            let (c, nrm, width) = path[k];
            let q = b as f64 - 0.5;
            let bend_share = (1. - k as f64 / BEND_STATIONS as f64).max(0.);
            let x = c.0 + q * th * nrm.0 + (x0 - rf) * bend_share;
            let y = c.1 + q * th * nrm.1;
            frame.world(x, y, z0 * width)
        };
        let uv = |face: Face, k: usize, a: usize, b: usize| {
            let z = hub[a][b].2 * path[k].2;
            let q = b as f64 * th;
            match face {
                Face::Side(_) => [along[k], q],
                Face::Edge(_) => [along[k], z],
                Face::Cap => [z, q],
            }
        };
        extrude_patch(&mut shell, &ids, stations, &pos, &uv, Piece::Nut);
    }
    mesh.append(&shell, None, 0.);
    let dims = format!("d1 {} · d2 {} · h {} mm", g(df), g(db), g(h));
    let label = format!("{}  ·  Tee Nut {}  ·  {dims}", norm_label(&t.norm), prm.iso);
    Ok((merge_exact(mesh), hh, label))
}
