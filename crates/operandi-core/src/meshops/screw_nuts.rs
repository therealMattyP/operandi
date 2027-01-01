//! The Screw op's nuts, washers and standoffs (`meshop_screw.rs`): hex
//! (ISO 4032), thin (ISO 4035), square (DIN 562), flange (ISO 4161),
//! nylon insert (DIN 985) and acorn nuts (DIN 1587), the hex standoff,
//! flat washers (ISO 7089, ISO 7093) and the spring lock washer (DIN 127
//! B).
//!
//! The hex nut, standoff and washers are ported from the author's own Modo
//! screw kit (`screw_core.py`), contributed by its author (GitHub
//! #185); the other parts are new. A nut is its internal thread welded
//! to its outer shell at both countersink rings.
use crate::screw_fill::disc_fill;
use crate::screw_parts::{
    Catalog, PIVOT_TOP, Part, PartKind, Piece, ScrewError, ScrewParams, ScrewResult, add_marks,
    finish, g, merge_exact, round_to, segments_for,
};
use crate::screw_shells::{self, NutTop};
use crate::screw_thread::{BodySpec, Internal, build_iso_body};
use crate::screw_uv::CHART_INNER;

/// A nut's dimensions as built: across flats, thread height and outside.
struct NutDims {
    s: f64,
    m: f64,
    sides: usize,
    top: NutTop,
    norm: String,
    name: &'static str,
    dims: String,
}

fn missing(what: &str, iso: &str) -> ScrewError {
    format!("The {what} isn't made in {iso}")
}

/// The catalog's dimensions for the nut `kind` in size `iso` (mm → m).
fn nut_dims(prm: &ScrewParams, cat: &Catalog, d: f64) -> Result<NutDims, ScrewError> {
    let iso = prm.iso;
    let mm = |v: f64| v * 1e-3;
    let flat = |s: f64, m: f64, norm: &str, name: &'static str, sides: usize| NutDims {
        s: mm(s),
        m: mm(m),
        sides,
        top: NutTop::Flat,
        norm: norm.to_string(),
        name,
        dims: format!("SW {} · m {} mm", g(s), g(m)),
    };
    Ok(match prm.part {
        PartKind::Nut => {
            let t = &cat.muttern;
            let &[s, m] = t.masse_mm.get(iso).ok_or_else(|| missing("hex nut", iso))?;
            flat(s, m, &t.norm, "Hex Nut", 6)
        }
        PartKind::ThinNut => {
            let t = &cat.muttern_flach;
            let &[s, m] = t
                .masse_mm
                .get(iso)
                .ok_or_else(|| missing("thin nut", iso))?;
            flat(s, m, &t.norm, "Thin Hex Nut", 6)
        }
        PartKind::SquareNut => {
            let t = &cat.vierkantmuttern;
            let &[s, m] = t
                .masse_mm
                .get(iso)
                .ok_or_else(|| missing("square nut", iso))?;
            flat(s, m, &t.norm, "Square Nut", 4)
        }
        PartKind::FlangeNut => {
            let t = &cat.muttern_flansch;
            let &[s, m, dc, c] = t
                .masse_mm
                .get(iso)
                .ok_or_else(|| missing("flange nut", iso))?;
            let mut n = flat(s, m, &t.norm, "Hex Flange Nut", 6);
            n.top = NutTop::Flange(mm(dc), mm(c));
            n.dims = format!("SW {} · m {} · dc {} mm", g(s), g(m), g(dc));
            n
        }
        PartKind::InsertNut => {
            let t = &cat.muttern_sicherung;
            let &[s, h, m] = t
                .masse_mm
                .get(iso)
                .ok_or_else(|| missing("nylon insert nut", iso))?;
            let mut n = flat(s, m, &t.norm, "Nylon Insert Lock Nut", 6);
            let p = cat.groessen[iso].p * 1e-3;
            n.top = NutTop::Insert {
                h: mm(h),
                r_ins: 0.5 * d - 0.62 * p,
            };
            n.dims = format!("SW {} · h {} mm", g(s), g(h));
            n
        }
        PartKind::AcornNut => {
            let t = &cat.hutmuttern;
            let &[s, h, m, depth] = t
                .masse_mm
                .get(iso)
                .ok_or_else(|| missing("acorn nut", iso))?;
            let mut n = flat(s, m, &t.norm, "Acorn Nut", 6);
            n.top = NutTop::Dome {
                h: mm(h),
                t: mm(depth).min(mm(h) - 0.3 * d),
            };
            n.dims = format!("SW {} · h {} mm", g(s), g(h));
            n
        }
        _ => {
            // Standoff: the nut's hex shell, as long as the Length value.
            let t = &cat.abstandsbolzen;
            let &s = t
                .masse_mm
                .get(iso)
                .ok_or_else(|| missing("hex standoff", iso))?;
            let m = prm.length.max(1.5 * d);
            NutDims {
                s: mm(s),
                m,
                sides: 6,
                top: NutTop::Flat,
                norm: "Hex, female/female".into(),
                name: "Hex Standoff",
                dims: format!("SW {} · L {} mm", g(s), g(round_to(m * 1e3, 6))),
            }
        }
    })
}

/// A nut or standoff: internal thread and shell, welded.
fn build_nut(
    prm: &ScrewParams,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, String), ScrewError> {
    let size = &cat.groessen[prm.iso];
    let (d, p) = (size.d * 1e-3, size.p * 1e-3);
    let nd = nut_dims(prm, cat, d)?;
    // A square nut's corners need rays at every 90°.
    let mut n = segments_for(prm.res.segments);
    if nd.sides == 4 && !n.is_multiple_of(4) {
        n *= 2;
    }
    let r_c = 0.54 * d;
    let thread_top = match nd.top {
        NutTop::Dome { t, .. } => t,
        _ => nd.m,
    };
    let mut s = BodySpec::new(d, p, 0., thread_top, n);
    s.mode = prm.res.mode;
    s.flank_points = prm.res.flank_points.min(4);
    s.subd = prm.subd;
    s.internal = Some(Internal {
        r_lo: 0.5 * d - 0.5413 * p,
        r_hi: 0.5 * d + 0.03 * p,
        r_c,
        tan_c: 60f64.to_radians().tan(),
    });
    let inner = build_iso_body(&s)?;
    let mut body = inner.part;
    if let (NutTop::Dome { .. }, Some(top)) = (nd.top, &inner.top_ring) {
        // The blind end: a drill cone above the thread.
        let cone = move |r: f64| thread_top + (r_c - r) * 31f64.to_radians().tan();
        for q in disc_fill(&mut body, top, &cone, prm.res.fill, false, false) {
            body.push_poly(q, None, Piece::Nut, CHART_INNER);
        }
    }
    let sh =
        screw_shells::build_nut_shell(nd.s, nd.m, r_c, n, nd.sides, nd.top, prm.subd, prm.res.fill);
    body.append(&sh.part, None, 0.);
    let mut mesh = merge_exact(body); // weld the countersink rings point for point
    let height = match nd.top {
        NutTop::Insert { h, .. } | NutTop::Dome { h, .. } => h,
        _ => nd.m,
    };
    if !prm.marks.0.trim().is_empty() || !prm.marks.1.trim().is_empty() {
        add_marks(
            &mut mesh,
            prm,
            &sh.top,
            Some(sh.band),
            None,
            d,
            0.,
            warnings,
        );
    }
    let label = format!("{}  ·  {} {}  ·  {}", nd.norm, nd.name, prm.iso, nd.dims);
    Ok((mesh, height, label))
}

/// A flat or spring washer.
fn build_washer(
    prm: &ScrewParams,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<(Part, f64, String), ScrewError> {
    let n = segments_for(prm.res.segments);
    let rays = n * prm.res.head_factor.clamp(1, 4);
    if !prm.marks.0.trim().is_empty() || !prm.marks.1.trim().is_empty() {
        warnings.push("Washers aren't marked".into());
    }
    if prm.part == PartKind::SpringWasher {
        let t = &cat.federringe;
        let &[d1, d2, th] = t
            .masse_mm
            .get(prm.iso)
            .ok_or_else(|| missing("spring lock washer", prm.iso))?;
        let mesh = screw_shells::build_spring_washer(d1 * 1e-3, d2 * 1e-3, th * 1e-3, rays);
        let dims = format!("d1 {} · d2 {} · s {} mm", g(d1), g(d2), g(th));
        let label = format!("{}  ·  Spring Lock Washer {}  ·  {dims}", t.norm, prm.iso);
        return Ok((mesh, 2. * th * 1e-3, label));
    }
    if prm.part == PartKind::ToothWasher {
        let t = &cat.zahnscheiben;
        let &[d1, d2, th, teeth] = t
            .masse_mm
            .get(prm.iso)
            .ok_or_else(|| missing("toothed lock washer", prm.iso))?;
        let teeth = teeth as usize;
        let k = crate::screw_lock_washers::points_per_tooth(rays, teeth);
        let mesh = crate::screw_lock_washers::build_tooth_washer(
            d1 * 1e-3,
            d2 * 1e-3,
            th * 1e-3,
            teeth,
            k,
        );
        let dims = format!(
            "d1 {} · d2 {} · s {} mm · {teeth} teeth",
            g(d1),
            g(d2),
            g(th)
        );
        let label = format!("{}  ·  Toothed Lock Washer {}  ·  {dims}", t.norm, prm.iso);
        let height = mesh.points.iter().map(|q| q[1]).fold(0., f64::max);
        return Ok((mesh, height, label));
    }
    let (spec, name) = if prm.part == PartKind::LargeWasher {
        (&cat.scheiben_gross, "Large Washer")
    } else {
        (&cat.scheiben, "Washer")
    };
    let &[d1, d2, h] = spec
        .masse_mm
        .get(prm.iso)
        .ok_or_else(|| missing(&name.to_lowercase(), prm.iso))?;
    let w = screw_shells::build_washer(d1 * 1e-3, d2 * 1e-3, h * 1e-3, rays, prm.subd);
    let dims = format!("d1 {} · d2 {} · h {} mm", g(d1), g(d2), g(h));
    let label = format!("{}  ·  {name} {}  ·  {dims}", spec.norm, prm.iso);
    Ok((w.part, h * 1e-3, label))
}

pub fn build_nut_or_washer(
    prm: &ScrewParams,
    cat: &Catalog,
    warnings: &mut Vec<String>,
) -> Result<ScrewResult, ScrewError> {
    let washer = matches!(
        prm.part,
        PartKind::Washer | PartKind::LargeWasher | PartKind::SpringWasher | PartKind::ToothWasher
    );
    let (mut mesh, height, label) = if washer {
        build_washer(prm, cat, warnings)?
    } else if crate::screw_special_nuts::is_special(prm.part) {
        crate::screw_special_nuts::build_special_nut(prm, cat, warnings)?
    } else {
        build_nut(prm, cat, warnings)?
    };
    if prm.thread_length > 0. && !washer {
        warnings.push("Thread Length is for screws".into());
    }
    let shift = if prm.pivot == PIVOT_TOP { -height } else { 0. };
    finish(&mut mesh, prm.uvs, shift);
    Ok(ScrewResult {
        mesh,
        total: height,
        nominal: height,
        label,
        warnings: std::mem::take(warnings),
    })
}
