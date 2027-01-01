//! Clay's build-up (spec brush-fixes-2027-01-01 CLAY, CLB-01..11): each dab
//! raises the points under it toward a plane a little above where the
//! surface is now, so a drag keeps building, ever more slowly. Clay with
//! Ctrl (cutting down) is `Stroke::clay_cut_moves` in sculpt.rs.
use super::*;

/// How far along the view the press surface is looked for, in radii.
const PRESS_SPOT_REACH: f64 = 1.;

impl Target {
    /// CLB-01: where the line of sight through `dab`'s centre meets the
    /// surface as it was at the press: the nearest place facing the viewer,
    /// or the centre itself when there's none near.
    fn press_spot(&self, dab: &Dab, scratch: &mut Vec<u32>) -> DVec3 {
        if self.furthest == 0. || dab.view == DVec3::ZERO {
            return dab.center;
        }
        let reach = PRESS_SPOT_REACH * dab.radius;
        // The lookup holds the polygons where they are now, which is at
        // most `furthest` from where they were.
        let half = dab.view.abs() * reach + DVec3::splat(self.furthest);
        scratch.clear();
        let grid = &self.faces.grid;
        grid.query(dab.center - half, dab.center + half, scratch);
        scratch.extend_from_slice(&self.faces.oversize);
        scratch.sort_unstable();
        scratch.dedup();
        let from = dab.center + dab.view * reach;
        let mut best: Option<f64> = None;
        for &f in scratch.iter() {
            let vs = &self.base.faces[f as usize].vertices;
            if (newell(&self.world_base, vs) * self.orient).dot(dab.view) <= 0. {
                continue;
            }
            let at = |k: usize| self.world_base[vs[k] as usize];
            for k in 1..vs.len() - 1 {
                let Some(depth) = ray_triangle(from, -dab.view, at(0), at(k), at(k + 1)) else {
                    continue;
                };
                let along = reach - depth;
                if along.abs() <= reach && best.is_none_or(|b| along.abs() < b.abs()) {
                    best = Some(along);
                }
            }
        }
        best.map_or(dab.center, |along| dab.center + dab.view * along)
    }

    /// The points a Clay dab reaches (CLB-01): those whose place at the
    /// press is within the radius of `spot`, facing the viewer and not
    /// locked, weighted by the tip alone.
    fn clay_touches(
        &mut self,
        dab: &Dab,
        spot: DVec3,
        tip: &Tip,
        scratch: &mut Vec<u32>,
    ) -> Vec<Touch> {
        let half = DVec3::splat(dab.radius + self.furthest);
        scratch.clear();
        self.points.query(spot - half, spot + half, scratch);
        let mut out = Vec::new();
        for &v in scratch.iter() {
            let i = v as usize;
            let t = self.world_base[i].distance(spot) / dab.radius;
            if self.frozen[i] || t >= 1. {
                continue;
            }
            if !self.partner.is_empty() {
                let mut found = std::mem::take(&mut self.partner_scratch);
                self.resolve_partner(v, &mut found);
                self.partner_scratch = found;
            }
            let normal = self.frame_normal(v);
            if normal.dot(dab.view) <= 0. {
                continue;
            }
            out.push(Touch {
                v,
                weight: tip.weight(t),
                normal,
                base_normal: self.press_normal(v),
                t,
            });
        }
        out
    }
}

impl Stroke {
    /// One Clay dab on target `i`.
    pub(super) fn clay_dab(&mut self, i: usize, dab: &Dab, mirrored: bool) {
        let settings = self.setup.settings;
        let tip = self.dab_tip(settings.tip);
        let spot = self.targets[i].press_spot(dab, &mut self.scratch);
        let touches = self.targets[i].clay_touches(dab, spot, &tip, &mut self.scratch);
        let n = self.clay_direction(i, dab, &touches, &tip, mirrored);
        let total: f64 = touches.iter().map(|t| t.weight).sum();
        if n == DVec3::ZERO || total <= 0. {
            return;
        }
        let t = &self.targets[i];
        // CLB-03, CLB-04: the plane through the points as they are now,
        // then Level above it.
        let sum: DVec3 = touches
            .iter()
            .map(|touch| t.world[touch.v as usize] * touch.weight)
            .sum();
        let plane_point = sum / total + n * (settings.level * dab.radius);
        let amount = (self.full_offset(dab) / dab.radius).abs();
        // CLB-10: falloff, pressure, paint tips and the mask scale the rise
        // last, so they don't tilt the plane.
        let scaled: Vec<Touch> = touches
            .into_iter()
            .map(|mut touch| {
                let falloff = t.falloff_w.as_ref().map_or(1., |w| w[touch.v as usize]);
                touch.weight *= falloff * dab.pressure.clamp(0., 1.);
                touch
            })
            .filter(|touch| touch.weight > 0.)
            .collect();
        let scaled = self.painted(i, dab, scaled, false);
        let limit = CLAY_RISE_LIMIT * dab.radius;
        let t = &mut self.targets[i];
        let mut moves = Vec::with_capacity(scaled.len());
        for touch in &scaled {
            let v = touch.v as usize;
            let p = t.world[v];
            let gap = n.dot(plane_point - p);
            if gap <= 0. {
                continue;
            }
            let fade = (1. - t.moved[v] / limit).max(0.);
            // Never past the plane, as before (Offset Amount above 100 %).
            let rise = gap * (amount * touch.weight * fade).clamp(0., 1.);
            t.moved[v] += rise;
            moves.push((touch.v, p + n * rise));
        }
        self.apply_moves(i, moves, &scaled);
    }

    /// CLB-02: the way a dab builds: the plain average of the press normals
    /// under it. The other normal modes keep the direction every dab brush
    /// uses.
    fn clay_direction(
        &mut self,
        i: usize,
        dab: &Dab,
        touches: &[Touch],
        tip: &Tip,
        mirrored: bool,
    ) -> DVec3 {
        let mode = self.setup.settings.normal_mode;
        let average = match mode {
            NormalMode::Average => touches
                .iter()
                .map(|t| t.base_normal)
                .sum::<DVec3>()
                .normalize_or_zero(),
            NormalMode::Vertex => {
                let weight = |t: f64| tip.weight(t);
                let now = self.targets[i].touches(
                    dab,
                    &weight,
                    Reach::FacingAcrossView,
                    &mut self.scratch,
                );
                let now = self.painted(i, dab, now, false);
                weighted_press_normal(&now, dab)
            }
            _ => dab.normal,
        };
        self.brush_normal(&self.targets[i], mode, dab, average, mirrored)
    }
}
