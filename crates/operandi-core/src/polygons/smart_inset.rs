// SPDX-FileCopyrightText: 2026 Yoshiaki Tazaki
// SPDX-FileCopyrightText: 2026 Operandi contributors
//
// SPDX-License-Identifier: GPL-2.0-or-later
//
// Adapted from Yoshiaki Tazaki's Smart Inset kit
// (https://github.com/tazee/SmartInset) at commit 11d38fe:
// source/safe_inset.cpp, source/padding_inset.cpp, source/inset_math.hpp.
// Only the SDK-free polygon maths was ported; the kit's Modo plug-in glue is
// not used. The kit's algorithms follow Kushiro's Blender add-ons "Safe
// Inset" and "Padding Inset" (GPL).
//
// Original notice (GPL-2.0-or-later):
//   The Original Code is Copyright (C) 2026 by Yoshiaki Tazaki.
//   This program is free software; you can redistribute it and/or modify it
//   under the terms of the GNU General Public License as published by the
//   Free Software Foundation; either version 2 of the License, or (at your
//   option) any later version.

//! Smart Inset (`poly.smartInset`, beyond Modo; Taz' Smart Inset kit): insets
//! each selected polygon in one of two modes that never self-intersect.
//!
//! * **Safe**: every corner walks along its inner bisector, but stops just
//!   before it would run into another corner's path or another edge's swept
//!   band (a straight-skeleton-style collision test). Extra corners are added
//!   where a stopped corner pokes through a side band. The cap keeps the
//!   polygon's slot; one side polygon per original edge.
//! * **Padding**: every edge moves inward by the offset; where the moved
//!   edges cross, the loop is split, and only the loops that lie inside
//!   become caps. A concave polygon can therefore split into several islands.
//!   With Connect, side polygons join each island to its stretch of the
//!   outline; without, the islands replace the polygon on their own. When a
//!   polygon splits into islands whose sides would overlap the outline,
//!   that polygon's caps stand alone (as without Connect).
//!
//! Shared rules (as Inset): nothing selected works on every polygon; new
//! polygons keep their polygon's tags; new corners get UVs from an affine
//! fit of the polygon's own UVs. Offset 0 (or negative; Smart Inset only
//! works inward) leaves the mesh as it is. A polygon that Padding shrinks
//! away completely is left unchanged.
//!
//! Provisional: the 2D merge tolerance of Padding is relative to the
//! polygon's size (the kit uses a fixed 1 mm).
use crate::corner_uv::records_from_uvs;
use crate::{Mesh, Result};
use glam::{DVec2, DVec3};

/// Smart Inset mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum SmartInsetMode {
    /// Bisector inset with collision clamping.
    #[default]
    Safe,
    /// Parallel edge offset with island splitting.
    Padding,
}

impl SmartInsetMode {
    pub const ALL: [Self; 2] = [Self::Safe, Self::Padding];
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "Safe",
            Self::Padding => "Padding",
        }
    }
    /// Script name (`mode:safe`, `mode:padding`).
    pub fn name(self) -> &'static str {
        match self {
            Self::Safe => "safe",
            Self::Padding => "padding",
        }
    }
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|m| m.name().eq_ignore_ascii_case(name) || m.label().eq_ignore_ascii_case(name))
    }
}

/// Smart Inset options (the kit's defaults).
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct SmartInsetParameters {
    pub mode: SmartInsetMode,
    /// Inset distance (item units in the core; world units in the tool).
    pub offset: f64,
    /// Safe: how far short of a collision a corner stops.
    pub threshold: f64,
    /// Safe: merge neighbouring inner corners closer than `merge_distance`.
    pub merge: bool,
    pub merge_distance: f64,
    /// Padding: join each island to the outline with side polygons.
    pub connect: bool,
    /// Padding: concave corners move along the edge normal instead of the
    /// bisector, so the cap stays flat-sided there.
    pub flat: bool,
    /// Safe: selected polygons that share an edge are inset as one group
    /// (GitHub #1829, Operandi's own option; off = the kit's one by one).
    pub group: bool,
}

impl Default for SmartInsetParameters {
    fn default() -> Self {
        Self {
            mode: SmartInsetMode::Safe,
            offset: 0.0,
            threshold: 0.01,
            merge: false,
            merge_distance: 0.04,
            connect: true,
            flat: false,
            group: false,
        }
    }
}

#[derive(Clone, Debug)]
pub struct SmartInsetResult {
    pub mesh: Mesh,
    /// The caps (empty when the input selection was empty).
    pub selected: Vec<u32>,
}

/// One polygon's result in its own 2D frame. Indices below `n` are the
/// polygon's own corners (in the order given to the solver), the rest index
/// `points` from `n`.
struct Local {
    points: Vec<DVec2>,
    faces: Vec<Vec<usize>>,
    is_cap: Vec<bool>,
}

/// Smart Inset `selected` polygons (all when empty).
pub fn smart_inset_geometry(
    source: &Mesh,
    selected: &[u32],
    params: &SmartInsetParameters,
) -> Result<SmartInsetResult> {
    source.validate()?;
    let chosen = chosen_polygons(source, selected, params)?;
    let keep = |mesh: Mesh| SmartInsetResult {
        mesh,
        selected: if selected.is_empty() {
            Vec::new()
        } else {
            chosen.iter().map(|&f| f as u32).collect()
        },
    };
    let offset = params.offset.max(0.0);
    if offset <= 1e-12 {
        return Ok(keep(source.clone()));
    }
    if params.group && params.mode == SmartInsetMode::Safe {
        return group_inset(source, selected, offset);
    }
    let local_params = SmartInsetParameters { offset, ..*params };
    let mut out = source.clone();
    let mut built = Built::default();
    for &f in &chosen {
        inset_one(source, f, &local_params, &mut out, &mut built)?;
    }
    let touched = attach_faces(source, &mut out, &mut built);
    carry_uvs(source, &mut out, &built.new_faces, &touched);
    // A side polygon whose corner stopped on the outline has no area.
    for f in (0..out.faces.len()).filter(|&f| f >= source.faces.len() || touched.contains(&f)) {
        if out.normal(f) == DVec3::ZERO {
            out.attributes.degenerate_faces.insert(f as u32);
        }
    }
    out.validate()
        .map_err(|e| format!("Smart Inset produced an invalid mesh ({e}); nothing changed"))?;
    let mut result = keep(out);
    if !selected.is_empty() {
        built.caps.sort_unstable();
        result.selected = built.caps;
    }
    Ok(result)
}

/// Safe with Group: each run of selected polygons that share edges is
/// inset as one. Only the group's outline moves in; one side polygon joins
/// each outline edge to its moved copy. It is Bevel's grouped inset (Shift
/// 0) with Stop Before Fold, so the group stops short of turning any of
/// its polygons over instead of crossing (the Safe promise).
fn group_inset(source: &Mesh, selected: &[u32], offset: f64) -> Result<SmartInsetResult> {
    let options = crate::BevelOptions {
        stop_at_fold: true,
        ..Default::default()
    };
    let crate::BevelResult {
        mesh,
        selected: caps,
        ..
    } = crate::bevel_geometry(source, selected, 0.0, offset, true, &options, None)
        .map_err(|e| e.replace("Bevel", "Smart Inset"))?;
    Ok(SmartInsetResult {
        mesh,
        selected: if selected.is_empty() {
            Vec::new()
        } else {
            caps
        },
    })
}

/// The polygons to inset (all when `selected` is empty), sorted, after
/// checking the options and that every one can be inset.
fn chosen_polygons(
    source: &Mesh,
    selected: &[u32],
    params: &SmartInsetParameters,
) -> Result<Vec<usize>> {
    for v in [params.offset, params.threshold, params.merge_distance] {
        if !v.is_finite() {
            return Err("Smart Inset needs finite distances".into());
        }
    }
    if crate::corner_uv::has_uncarried_corner_data(source) {
        return Err(
            "Smart Inset can't carry corner weights, colors or normals yet; nothing changed".into(),
        );
    }
    let mut chosen: Vec<usize> = if selected.is_empty() {
        (0..source.faces.len()).collect()
    } else {
        selected.iter().map(|&f| f as usize).collect()
    };
    chosen.sort_unstable();
    chosen.dedup();
    if chosen.iter().any(|&f| f >= source.faces.len()) {
        return Err("A selected polygon no longer exists".into());
    }
    for &f in &chosen {
        if source.faces[f].vertices.len() < 3 || source.is_polyline(f) {
            return Err("Smart Inset works on polygons with three or more corners".into());
        }
        if source.normal(f).normalize_or_zero() == DVec3::ZERO {
            return Err("Smart Inset needs polygons with a defined facing".into());
        }
    }
    Ok(chosen)
}

/// The polygons built so far, before they go into the mesh.
#[derive(Default)]
struct Built {
    /// Faces appended after the source's, with their home polygon.
    new_faces: Vec<(Vec<u32>, usize)>,
    /// Caps that replace a source slot.
    slots: Vec<(usize, Vec<u32>)>,
    caps: Vec<u32>,
    /// Indices into `new_faces` of caps beyond each polygon's first.
    extra_caps: Vec<usize>,
}

/// Solve polygon `f` in its own plane and record its new points in `out`
/// and its new polygons in `built`.
fn inset_one(
    source: &Mesh,
    f: usize,
    params: &SmartInsetParameters,
    out: &mut Mesh,
    built: &mut Built,
) -> Result<()> {
    let ring = &source.faces[f].vertices;
    let n = ring.len();
    let normal = source.normal(f).normalize_or_zero();
    let corners: Vec<DVec3> = ring.iter().map(|&v| source.vertices[v as usize]).collect();
    let Some(frame) = Frame::new(&corners, normal) else {
        return Err("Smart Inset needs polygons without zero-length edges".into());
    };
    let mut ps: Vec<DVec2> = corners.iter().map(|&c| frame.project(c)).collect();
    // Work counter-clockwise; remember the order to map back.
    let mut order: Vec<usize> = (0..n).collect();
    let flipped = signed_area(&ps) < 0.0;
    if flipped {
        ps.reverse();
        order.reverse();
    }
    let local = match params.mode {
        SmartInsetMode::Safe => Some(safe_inset(&ps, params)),
        SmartInsetMode::Padding => padding_inset(&ps, params)?,
    };
    let Some(local) = local else {
        // Shrunk away completely: the polygon stays as it is.
        built.caps.push(f as u32);
        return Ok(());
    };
    let base = out.vertices.len();
    for &q in &local.points {
        out.vertices.push(frame.unproject(q));
    }
    u32::try_from(out.vertices.len()).map_err(|_| "Mesh point budget exceeded")?;
    let map = |i: usize| -> u32 {
        if i < n {
            ring[order[i]]
        } else {
            (base + i - n) as u32
        }
    };
    let mut first_cap = true;
    for (face, &is_cap) in local.faces.iter().zip(&local.is_cap) {
        let mut vertices: Vec<u32> = face.iter().map(|&i| map(i)).collect();
        if flipped {
            vertices.reverse();
        }
        if is_cap && first_cap {
            first_cap = false;
            built.slots.push((f, vertices));
            built.caps.push(f as u32);
        } else {
            if is_cap {
                built.extra_caps.push(built.new_faces.len());
            }
            built.new_faces.push((vertices, f));
        }
    }
    if first_cap {
        // Connect off and no cap survived is caught above; a result
        // without a cap would leave the slot dangling.
        return Err("Smart Inset produced no cap; nothing changed".into());
    }
    Ok(())
}

/// Put the built polygons into `out` (caps into their slots, the rest
/// appended with their home polygon's tags); returns the slots replaced.
fn attach_faces(
    source: &Mesh,
    out: &mut Mesh,
    built: &mut Built,
) -> std::collections::BTreeSet<usize> {
    for (f, vertices) in &built.slots {
        out.faces[*f].vertices = vertices.clone();
    }
    let attributes = &source.attributes;
    for (vertices, template) in &built.new_faces {
        let mut face = source.faces[*template].clone();
        face.vertices = vertices.clone();
        face.uv = None;
        out.faces.push(face);
        if !attributes.smoothing_labels.is_empty() {
            let l = attributes.smoothing_labels[*template].clone();
            out.attributes.smoothing_labels.push(l);
        }
        if !attributes.representations.is_empty() {
            out.attributes
                .representations
                .push(attributes.representations[*template]);
        }
    }
    for &i in &built.extra_caps {
        built.caps.push((source.faces.len() + i) as u32);
    }
    built.slots.iter().map(|&(f, _)| f).collect()
}

/// UVs: an affine map from each inset polygon's plane to its corner UVs.
fn carry_uvs(
    source: &Mesh,
    out: &mut Mesh,
    new_faces: &[(Vec<u32>, usize)],
    touched: &std::collections::BTreeSet<usize>,
) {
    let homes: Vec<usize> = (0..source.faces.len())
        .chain(new_faces.iter().map(|&(_, t)| t))
        .collect();
    for (name, map) in out.uv_maps.iter_mut() {
        let rows = &source.uv_maps[name];
        let fits: std::collections::BTreeMap<usize, Option<crate::inset::Affine>> = touched
            .iter()
            .map(|&f| (f, crate::inset::Affine::fit(source, f, &rows[f])))
            .collect();
        *map = out
            .faces
            .iter()
            .zip(&homes)
            .enumerate()
            .map(|(fi, (face, &home))| {
                let Some(fit) = fits.get(&home) else {
                    return rows[fi].clone();
                };
                face.vertices
                    .iter()
                    .map(|&v| {
                        let original = source.faces[home].vertices.iter().position(|&x| x == v);
                        match original {
                            Some(c) => rows[home][c],
                            None => fit.as_ref().map(|a| a.at(out.vertices[v as usize])),
                        }
                    })
                    .collect()
            })
            .collect();
    }
    for (name, records) in out.attributes.uv_records.iter_mut() {
        *records = records_from_uvs(&out.faces, &out.uv_maps[name]);
    }
}

/// A polygon's plane: origin, in-plane axes, normal.
struct Frame {
    o: DVec3,
    x: DVec3,
    y: DVec3,
}

impl Frame {
    fn new(corners: &[DVec3], normal: DVec3) -> Option<Self> {
        let n = corners.len();
        let x = (0..n)
            .map(|i| corners[(i + 1) % n] - corners[i])
            .find(|e| e.length() > 1e-6)?;
        let x = (x - normal * normal.dot(x)).try_normalize()?;
        let y = normal.cross(x).try_normalize()?;
        Some(Self {
            o: corners[0],
            x,
            y,
        })
    }
    fn project(&self, p: DVec3) -> DVec2 {
        let d = p - self.o;
        DVec2::new(d.dot(self.x), d.dot(self.y))
    }
    fn unproject(&self, p: DVec2) -> DVec3 {
        self.o + self.x * p.x + self.y * p.y
    }
}

use crate::geometry::polygon_maths::signed_area;

fn bounds_size(ps: &[DVec2]) -> f64 {
    let (mut lo, mut hi) = (DVec2::splat(f64::INFINITY), DVec2::splat(f64::NEG_INFINITY));
    for &p in ps {
        lo = lo.min(p);
        hi = hi.max(p);
    }
    let s = (hi - lo).max_element();
    if s < 1e-6 { 1.0 } else { s }
}

fn angle_between(a: DVec2, b: DVec2) -> f64 {
    let (la, lb) = (a.length(), b.length());
    if la < 1e-9 || lb < 1e-9 {
        return 0.0;
    }
    (a.dot(b) / (la * lb)).clamp(-1.0, 1.0).acos()
}

/// Inward bisector at a corner of a counter-clockwise polygon, from the
/// outgoing edge `m1` (next − corner) and `m2` (previous − corner).
fn bisector(m1: DVec2, m2: DVec2) -> DVec2 {
    let c1 = DVec2::new(-m1.y, m1.x).normalize_or_zero();
    let c2 = DVec2::new(m2.y, -m2.x).normalize_or_zero();
    (c1 + c2).normalize_or_zero()
}

/// Left normal of an edge direction (inward for counter-clockwise).
fn turn(m: DVec2) -> DVec2 {
    let n = m.normalize_or_zero();
    DVec2::new(-n.y, n.x)
}

fn intersect_lines(p1: DVec2, p2: DVec2, p3: DVec2, p4: DVec2) -> Option<DVec2> {
    let denom = (p1.x - p2.x) * (p3.y - p4.y) - (p1.y - p2.y) * (p3.x - p4.x);
    if denom.abs() < 1e-12 {
        return None;
    }
    let t1 = p1.x * p2.y - p1.y * p2.x;
    let t2 = p3.x * p4.y - p3.y * p4.x;
    Some(DVec2::new(
        (t1 * (p3.x - p4.x) - (p1.x - p2.x) * t2) / denom,
        (t1 * (p3.y - p4.y) - (p1.y - p2.y) * t2) / denom,
    ))
}

fn intersect_segments(p1: DVec2, p2: DVec2, p3: DVec2, p4: DVec2) -> Option<DVec2> {
    const EPS: f64 = 1e-8;
    let (r, s) = (p2 - p1, p4 - p3);
    let den = r.perp_dot(s);
    if den.abs() < 1e-12 {
        return None;
    }
    let q = p3 - p1;
    let t = q.perp_dot(s) / den;
    let u = q.perp_dot(r) / den;
    ((-EPS..=1.0 + EPS).contains(&t) && (-EPS..=1.0 + EPS).contains(&u)).then(|| p1 + r * t)
}

fn is_left(p0: DVec2, p1: DVec2, p2: DVec2) -> f64 {
    (p1.x - p0.x) * (p2.y - p0.y) - (p2.x - p0.x) * (p1.y - p0.y)
}

/// Winding-number point-in-polygon test.
fn inside(point: DVec2, poly: &[DVec2]) -> bool {
    let n = poly.len();
    let mut wn = 0i32;
    for i in 0..n {
        let (a, b) = (poly[i], poly[(i + 1) % n]);
        if a.y <= point.y {
            if b.y > point.y && is_left(a, b, point) > 0.0 {
                wn += 1;
            }
        } else if b.y <= point.y && is_left(a, b, point) < 0.0 {
            wn -= 1;
        }
    }
    wn != 0
}

// ---- Safe ------------------------------------------------------------------

/// Distance from `pin` to the infinite line through `a`, `b` is below `offset`.
fn near_line(pin: DVec3, a: DVec3, b: DVec3, offset: f64) -> bool {
    let m1 = b - a;
    let len_sq = m1.length_squared();
    if len_sq < 1e-12 {
        return (pin - a).length() < offset;
    }
    let along = m1.dot(pin - a) / len_sq;
    (pin - (a + m1 * along)).length() < offset
}

/// Where segment `p1`-`p2` meets the swept band `quad` (grown by `offset`).
fn hits_band(p1: DVec3, p2: DVec3, quad: &[DVec3; 4], normal: DVec3, offset: f64) -> Option<DVec3> {
    let cen = (quad[0] + quad[1] + quad[2] + quad[3]) * 0.25;
    let den = normal.dot(p2 - p1);
    if den.abs() < 1e-6 {
        return None;
    }
    let t = normal.dot(cen - p1) / den;
    if !(0.0..=1.0).contains(&t) {
        return None;
    }
    let pin = p1 + (p2 - p1) * t;
    let grown: Vec<DVec3> = quad
        .iter()
        .map(|&q| {
            let m = q - cen;
            cen + m.normalize_or_zero() * (m.length() + offset)
        })
        .collect();
    if near_line(pin, grown[0], grown[3], offset) || near_line(pin, grown[1], grown[2], offset) {
        return Some(pin);
    }
    let qx = (grown[1] - grown[0]).normalize_or_zero();
    let qy = normal.cross(qx).normalize_or_zero();
    let flat: Vec<DVec2> = grown
        .iter()
        .map(|&g| DVec2::new((g - cen).dot(qx), (g - cen).dot(qy)))
        .collect();
    let d = pin - cen;
    inside(DVec2::new(d.dot(qx), d.dot(qy)), &flat).then_some(pin)
}

fn safe_inset(ps: &[DVec2], params: &SmartInsetParameters) -> Local {
    let n = ps.len();
    let maxlen = bounds_size(ps);
    let threshold = params.threshold.max(0.0);
    let mut mids = Vec::with_capacity(n);
    let mut degs = Vec::with_capacity(n);
    for i in 0..n {
        let (prev, next) = ((i + n - 1) % n, (i + 1) % n);
        let (m1, m2) = (ps[next] - ps[i], ps[prev] - ps[i]);
        mids.push(bisector(m1, m2));
        degs.push((angle_between(m1, m2) * 0.5).sin());
    }
    // Each corner's path raised into a prism roof at height `maxlen`.
    let roof: Vec<DVec3> = (0..n)
        .map(|i| {
            let d = if degs[i] < 1e-6 {
                maxlen
            } else {
                maxlen / degs[i]
            };
            (ps[i] + mids[i] * d).extend(maxlen)
        })
        .collect();
    let mut inner: Vec<DVec2> = Vec::with_capacity(n);
    for i in 0..n {
        let (next, prev) = ((i + 1) % n, (i + n - 1) % n);
        let p1 = ps[i].extend(0.0);
        let mut limit = f64::INFINITY;
        // Collision with the other edges' swept bands.
        for k in 0..n {
            let k2 = (k + 1) % n;
            if k == i || k2 == i {
                continue;
            }
            let quad = [ps[k].extend(0.0), ps[k2].extend(0.0), roof[k2], roof[k]];
            let s1 = (quad[1] - quad[0])
                .cross(quad[3] - quad[0])
                .normalize_or_zero();
            if let Some(pin) = hits_band(p1, roof[i], &quad, s1, threshold) {
                limit = limit.min((pin.truncate() - ps[i]).length());
            }
        }
        // Where the neighbours' bisectors meet this one.
        for j in [next, prev] {
            if let Some(pin) = intersect_lines(
                ps[i],
                ps[i] + mids[i] * 1000.0,
                ps[j],
                ps[j] + mids[j] * 1000.0,
            ) && (pin - ps[i]).dot(mids[i]) > 0.0
                && (pin - ps[j]).dot(mids[j]) > 0.0
            {
                limit = limit.min((pin - ps[i]).length());
            }
        }
        let wanted = if degs[i] < 1e-6 {
            0.0
        } else {
            params.offset / degs[i]
        };
        let reach = limit.min(wanted) * (1.0 - threshold).max(0.0);
        inner.push(ps[i] + mids[i] * reach);
    }
    // Where another corner's path pokes through edge i's side band, add a
    // corner on the inner edge just past it.
    let mut adds: Vec<Vec<(f64, DVec2)>> = vec![Vec::new(); n];
    for i in 0..n {
        let i2 = (i + 1) % n;
        let quad = [ps[i], ps[i2], inner[i2], inner[i]];
        let edge = inner[i2] - inner[i];
        for k in 0..n {
            if k == i || k == i2 {
                continue;
            }
            let (a, b) = (ps[k], inner[k]);
            let crossing = intersect_segments(a, b, quad[0], quad[1]).is_some()
                || inside(a, &quad)
                || inside(b, &quad);
            let arrow = b - a;
            if crossing && arrow.length() > 1e-6 {
                let q = a + arrow.normalize() * (arrow.length() + threshold);
                let t = if edge.length_squared() > 0.0 {
                    (q - inner[i]).dot(edge) / edge.length_squared()
                } else {
                    0.0
                };
                adds[i].push((t, q));
            }
        }
        adds[i].sort_by(|a, b| a.0.total_cmp(&b.0));
    }
    // The inner loop: (position, original corner or None).
    let mut nodes: Vec<(DVec2, Option<usize>)> = Vec::new();
    for i in 0..n {
        nodes.push((inner[i], Some(i)));
        nodes.extend(adds[i].iter().map(|&(_, q)| (q, None)));
    }
    // Merge neighbouring inner corners (Merge option).
    let mut ids: Vec<usize> = (0..nodes.len()).collect();
    if params.merge && params.merge_distance > 1e-9 {
        for j in 1..nodes.len() {
            if (nodes[j].0 - nodes[ids[j - 1]].0).length() < params.merge_distance {
                ids[j] = ids[j - 1];
            }
        }
        let last = nodes.len() - 1;
        if ids[last] != ids[0] && (nodes[ids[last]].0 - nodes[0].0).length() < params.merge_distance
        {
            let gone = ids[last];
            for id in ids.iter_mut().filter(|id| **id == gone) {
                *id = 0;
            }
        }
    }
    // Renumber the surviving nodes after the n outline corners.
    let mut number = vec![usize::MAX; nodes.len()];
    let mut points = Vec::new();
    for j in 0..nodes.len() {
        if number[ids[j]] == usize::MAX {
            number[ids[j]] = n + points.len();
            points.push(nodes[ids[j]].0);
        }
    }
    let index = |j: usize| number[ids[j]];
    let mut faces = Vec::new();
    let mut is_cap = Vec::new();
    let cap = dedup_ring((0..nodes.len()).map(index).collect());
    if cap.len() >= 3 {
        faces.push(cap);
        is_cap.push(true);
    }
    let position: Vec<usize> = (0..n)
        .map(|i| nodes.iter().position(|nd| nd.1 == Some(i)).unwrap_or(0))
        .collect();
    for i in 0..n {
        let i2 = (i + 1) % n;
        let (start, end) = (position[i], position[i2]);
        let mut chain = vec![start];
        let mut c = start;
        while c != end {
            c = (c + 1) % nodes.len();
            chain.push(c);
        }
        let mut side = vec![i, i2];
        side.extend(chain.iter().rev().map(|&j| index(j)));
        let side = dedup_ring(side);
        if side.len() >= 3 {
            faces.push(side);
            is_cap.push(false);
        }
    }
    Local {
        points,
        faces,
        is_cap,
    }
}

/// Drop consecutive repeats (cyclically).
fn dedup_ring(mut ring: Vec<usize>) -> Vec<usize> {
    ring.dedup();
    while ring.len() > 1 && ring.first() == ring.last() {
        ring.pop();
    }
    ring
}

// ---- Padding -----------------------------------------------------------------

#[derive(Clone, Copy)]
struct Node {
    co: DVec2,
    origin: usize,
    next: usize,
    prev: usize,
}

/// First crossing of `p1`→next with an edge of the loop list `bs`.
fn find_crossing(nodes: &[Node], bs: &[usize], p1: usize) -> Option<(DVec2, usize, usize)> {
    let p2 = nodes[p1].next;
    for &p3 in bs {
        let p4 = nodes[p3].next;
        if p1 == p3 || p1 == p4 || p2 == p3 || p2 == p4 {
            continue;
        }
        if let Some(x) = intersect_segments(nodes[p1].co, nodes[p2].co, nodes[p3].co, nodes[p4].co)
        {
            const THS: f64 = 1e-5;
            if [p1, p2, p3, p4]
                .iter()
                .any(|&p| (x - nodes[p].co).length() <= THS)
            {
                continue;
            }
            return Some((x, p3, p4));
        }
    }
    None
}

/// Split the offset loop at its self-crossings into simple loops.
fn divide_all(nodes: &mut Vec<Node>, start: Vec<usize>) -> Result<Vec<Vec<usize>>> {
    let mut bs = start;
    let mut done = Vec::with_capacity(bs.len() * 2);
    let mut budget = 200_000usize;
    while let Some(p1) = bs.pop() {
        budget = budget
            .checked_sub(1)
            .ok_or("Smart Inset couldn't untangle this polygon's offset; nothing changed")?;
        let Some((x, p3, p4)) = find_crossing(nodes, &bs, p1) else {
            done.push(p1);
            continue;
        };
        let p2 = nodes[p1].next;
        let k1 = nodes.len();
        let k2 = k1 + 1;
        let o2 = nodes[p2].origin;
        let o4 = nodes[p4].origin;
        nodes.push(Node {
            co: x,
            origin: o2,
            next: p4,
            prev: p1,
        });
        nodes.push(Node {
            co: x,
            origin: o4,
            next: p2,
            prev: p3,
        });
        nodes[p1].next = k1;
        nodes[p4].prev = k1;
        nodes[p3].next = k2;
        nodes[p2].prev = k2;
        bs.extend([k1, k2, p1]);
    }
    let mut visited = vec![false; nodes.len()];
    let mut loops = Vec::new();
    for &start in &done {
        if visited[start] {
            continue;
        }
        let mut ring = Vec::new();
        let mut c = start;
        let mut closed = false;
        while !visited[c] {
            visited[c] = true;
            ring.push(c);
            c = nodes[c].next;
            if c == start {
                closed = true;
                break;
            }
        }
        if closed && ring.len() >= 3 {
            loops.push(ring);
        }
    }
    Ok(loops)
}

fn center_point(nodes: &[Node], ring: &[usize], direction: DVec2, reach: f64) -> DVec2 {
    let cen = ring.iter().map(|&p| nodes[p].co).sum::<DVec2>() / ring.len() as f64;
    let hits: Vec<DVec2> = ring
        .iter()
        .filter_map(|&p| {
            intersect_segments(
                cen,
                cen + direction * reach,
                nodes[p].co,
                nodes[nodes[p].next].co,
            )
        })
        .collect();
    if hits.len() % 2 == 1 || hits.len() < 2 {
        cen
    } else {
        (hits[0] + hits[1]) * 0.5
    }
}

/// A loop is a cap when a point inside it has positive winding over all loops.
fn is_inner_loop(nodes: &[Node], loops: &[Vec<usize>], ring: &[usize], reach: f64) -> bool {
    let direction = DVec2::Y;
    let center = center_point(nodes, ring, direction, reach);
    let mut winding = 0i32;
    for boundary in loops {
        for i in 0..boundary.len() {
            let (a, b) = (
                nodes[boundary[i]].co,
                nodes[boundary[(i + 1) % boundary.len()]].co,
            );
            if intersect_segments(center, center + direction * reach, a, b).is_none() {
                continue;
            }
            if (a - center).perp_dot(direction) > 0.0 {
                winding += 1;
            } else {
                winding -= 1;
            }
        }
    }
    winding > 0
}

fn merge_close(points: &mut Vec<DVec2>, origins: &mut Vec<usize>, eps: f64) {
    loop {
        let n = points.len();
        if n < 3 {
            return;
        }
        let keep: Vec<bool> = (0..n)
            .map(|i| (points[(i + 1) % n] - points[i]).length() >= eps)
            .collect();
        if keep.iter().all(|&k| k) {
            return;
        }
        let mut k = keep.iter();
        points.retain(|_| *k.next().unwrap());
        let mut k = keep.iter();
        origins.retain(|_| *k.next().unwrap());
    }
}

fn padding_inset(ps: &[DVec2], params: &SmartInsetParameters) -> Result<Option<Local>> {
    let n = ps.len();
    let inset = params.offset;
    let maxlen = bounds_size(ps);
    let concave = |a: DVec2, b: DVec2, c: DVec2| (c - b).perp_dot(a - b) <= 0.0;
    let mut nodes: Vec<Node> = Vec::new();
    let mut bs: Vec<usize> = Vec::new();
    let mut add = |nodes: &mut Vec<Node>, co: DVec2, origin: usize| {
        bs.push(nodes.len());
        nodes.push(Node {
            co,
            origin,
            next: 0,
            prev: 0,
        });
    };
    for i in 0..n {
        let prev = (i + n - 1) % n;
        let next = (i + 1) % n;
        let after = (next + 1) % n;
        let (p1, p2) = (ps[i], ps[next]);
        let con1 = concave(ps[prev], p1, p2);
        let con2 = concave(p1, p2, ps[after]);
        let edge = p2 - p1;
        let mid_p1 = bisector(edge, ps[prev] - p1);
        let mid_p2 = bisector(ps[after] - p2, p1 - p2);
        let sin1 = (angle_between(edge, ps[prev] - p1) * 0.5).sin();
        let sin2 = (angle_between(ps[after] - p2, p1 - p2) * 0.5).sin();
        if !con1 {
            add(&mut nodes, p1, i);
        } else if params.flat {
            add(&mut nodes, p1 + mid_p1 * inset, i);
        }
        let perpendicular = turn(edge) * inset;
        let mid1 = if con1 && !params.flat && sin1 > 1e-4 {
            mid_p1 * (inset / sin1)
        } else {
            perpendicular
        };
        let mid2 = if con2 && !params.flat && sin2 > 1e-4 {
            mid_p2 * (inset / sin2)
        } else {
            perpendicular
        };
        add(&mut nodes, p1 + mid1, i);
        add(&mut nodes, p2 + mid2, next);
    }
    let count = bs.len();
    for i in 0..count {
        let j = (i + 1) % count;
        nodes[bs[i]].next = bs[j];
        nodes[bs[j]].prev = bs[i];
    }
    let loops = divide_all(&mut nodes, bs)?;
    let reach = maxlen * 1000.0;
    let eps = (maxlen * 1e-4).min(1e-3);
    let mut islands: Vec<(Vec<DVec2>, Vec<usize>)> = Vec::new();
    for ring in &loops {
        if !is_inner_loop(&nodes, &loops, ring, reach) {
            continue;
        }
        let mut points: Vec<DVec2> = ring.iter().map(|&p| nodes[p].co).collect();
        let mut origins: Vec<usize> = ring.iter().map(|&p| nodes[p].origin).collect();
        merge_close(&mut points, &mut origins, eps);
        if points.len() >= 3 && signed_area(&points) > 0.0 {
            islands.push((points, origins));
        }
    }
    if islands.is_empty() {
        return Ok(None);
    }
    let mut points = Vec::new();
    let mut faces = Vec::new();
    let mut is_cap = Vec::new();
    let mut rings = Vec::new();
    for (island, _) in &islands {
        let ring: Vec<usize> = (0..island.len()).map(|k| n + points.len() + k).collect();
        points.extend_from_slice(island);
        faces.push(ring.clone());
        is_cap.push(true);
        rings.push(ring);
    }
    if params.connect {
        for (ring, (_, origins)) in rings.iter().zip(&islands) {
            let m = ring.len();
            for i in 0..m {
                let j = (i + 1) % m;
                // Node origins run one corner ahead of the outline anchors.
                let from = (origins[j] + n - 1) % n;
                let to = (origins[(j + 1) % m] + n - 1) % n;
                let mut face = vec![ring[j], ring[i]];
                let mut b = from;
                let mut reached = false;
                for _ in 0..=n {
                    face.push(b);
                    if b == to {
                        reached = true;
                        break;
                    }
                    b = (b + 1) % n;
                }
                if reached && face.len() >= 3 {
                    faces.push(face);
                    is_cap.push(false);
                }
            }
        }
    }
    // Islands of a split polygon can't all be joined to the one outline
    // without side polygons overlapping it; then the caps stand alone.
    if !is_clean_patch(&faces) {
        let caps = rings.len();
        faces.truncate(caps);
        is_cap.truncate(caps);
    }
    Ok(Some(Local {
        points,
        faces,
        is_cap,
    }))
}

/// No polygon repeats a corner and no edge runs the same way twice.
fn is_clean_patch(faces: &[Vec<usize>]) -> bool {
    let mut seen = std::collections::HashSet::new();
    faces.iter().all(|f| {
        let mut corners = f.clone();
        corners.sort_unstable();
        corners.dedup();
        corners.len() == f.len() && (0..f.len()).all(|i| seen.insert((f[i], f[(i + 1) % f.len()])))
    })
}
