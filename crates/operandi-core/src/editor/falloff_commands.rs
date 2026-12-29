//! The tool falloff's commands: the active falloff, the ones stacked on it,
//! and what they are drawn, painted or picked with. Each re-applies the live
//! tool. Undo is `falloff_history.rs`.
use crate::{Command, Editor, Falloff, MixMode, Result, TweakGrab};
use glam::DVec3;
use std::collections::BTreeMap;
use std::sync::Arc;

impl Editor {
    /// Runs a falloff command, without its undo step.
    pub(super) fn dispatch_falloff(&mut self, cmd: Command) -> Result<()> {
        match cmd {
            Command::SpatialFalloff(field) => self.set_spatial_falloff(field),
            Command::FalloffPath(points) => self.set_falloff_path(points),
            Command::FalloffStamps(stamps) => self.set_falloff_stamps(stamps),
            Command::FalloffElementPick(pick) => self.set_falloff_element(pick),
            Command::SpatialFalloffMix(mix) => self.set_falloff_mix(mix),
            Command::AddedFalloffs(added) => self.set_added_falloffs(added),
            _ => unreachable!("only falloff commands come here"),
        }
    }

    /// `Command::SpatialFalloff`: picks the active falloff, edits it, or
    /// clears the whole stack.
    fn set_spatial_falloff(&mut self, field: Option<Falloff>) -> Result<()> {
        if let Some(field) = field {
            field.validate()?;
        }
        if self
            .session
            .live
            .as_ref()
            .is_some_and(|l| !self.takes_falloff(l.tool))
        {
            return Err(crate::tool_card::falloff_refusal());
        }
        let mut next = self.clone();
        // VMF-10: picking another type replaces the whole stack; editing
        // the active falloff's fields keeps what was added on top.
        let same_kind =
            matches!((self.spatial_falloff, field), (Some(a), Some(b)) if a.same_kind(b));
        if !same_kind {
            next.added_falloffs.clear();
            next.spatial_falloff_mix = MixMode::default();
        }
        next.spatial_falloff = field;
        if !same_kind {
            next.falloff_element = None;
            next.falloff_stamps.clear();
        }
        // FAL-M-03: each type keeps its last settings for reactivation.
        match field {
            Some(Falloff::Linear(f)) => next.linear_falloff_preset = f,
            Some(Falloff::Radial(f)) => next.radial_falloff_preset = f,
            _ => {}
        }
        self.show_with_falloff(next)
    }

    /// `Command::FalloffPath` (FO-53).
    fn set_falloff_path(&mut self, points: Vec<DVec3>) -> Result<()> {
        if points.iter().any(|p| !p.is_finite()) {
            return Err("Path points must be numbers".into());
        }
        let mut next = self.clone();
        next.falloff_path = points;
        self.show_with_falloff(next)
    }

    /// `Command::FalloffStamps`: weights drawn or painted over the view.
    fn set_falloff_stamps(&mut self, stamps: BTreeMap<(usize, u64), Vec<f64>>) -> Result<()> {
        if self.spatial_falloff.is_none() && !stamps.is_empty() {
            return Err("Pick a falloff first".into());
        }
        if stamps.values().flatten().any(|w| !w.is_finite()) {
            return Err("Falloff weights must be numbers".into());
        }
        let mut next = self.clone();
        next.falloff_stamps = stamps.into_iter().map(|(k, w)| (k, Arc::new(w))).collect();
        self.show_with_falloff(next)
    }

    /// `Command::FalloffElementPick` (FO-45).
    fn set_falloff_element(&mut self, pick: Option<TweakGrab>) -> Result<()> {
        // FO-45: the pick only counts while an Element layer is stacked.
        if pick.is_some()
            && !self.active_falloff().is_some_and(|f| {
                std::iter::once(f.first)
                    .chain(f.added.iter().map(|a| a.0))
                    .any(|l| matches!(l, Falloff::Element(_)))
            })
        {
            return Err("Pick the Element falloff first".into());
        }
        let mut next = self.clone();
        if pick.is_some() && pick != self.falloff_element {
            next.start_fresh_push();
        }
        next.falloff_element = pick;
        self.show_with_falloff(next)
    }

    /// #2721: Element Push keeps what it did to the last element and starts
    /// at zero Distance on the next one. The drags stay tweaks of one
    /// session (`tweak_session_base`), as a transform tool's do.
    fn start_fresh_push(&mut self) {
        let Some(live) = self
            .session
            .live
            .as_mut()
            .filter(|l| l.tool == crate::Tool::Push && l.applied && l.preview_error.is_none())
        else {
            return;
        };
        live.base = self.scene.clone();
        live.identity_base = Some(self.identities.current.clone());
        live.identity_preview = None;
        live.params.shift = 0.;
        live.applied = false;
    }

    /// `Command::SpatialFalloffMix`.
    fn set_falloff_mix(&mut self, mix: MixMode) -> Result<()> {
        if self.spatial_falloff.is_none() {
            return Err("Pick a falloff first".into());
        }
        // FO-32: no effect on the first layer, so nothing re-applies. With
        // Element Move it sits on the tool's own falloff, and the next
        // grab reads it (EMV-41).
        self.spatial_falloff_mix = mix;
        Ok(())
    }

    /// `Command::AddedFalloffs`: the falloffs stacked on the active one.
    fn set_added_falloffs(&mut self, added: Vec<(Falloff, MixMode)>) -> Result<()> {
        if self.spatial_falloff.is_none() && !added.is_empty() {
            return Err("Pick a falloff first; added falloffs stack on top of it".into());
        }
        for (f, _) in &added {
            f.validate()?;
        }
        let mut next = self.clone();
        next.remap_falloff_stamps(&added);
        next.added_falloffs = added;
        self.show_with_falloff(next)
    }

    /// Re-applies the live tool of `next`, which has a changed falloff, and
    /// takes it over when that worked.
    fn show_with_falloff(&mut self, mut next: Editor) -> Result<()> {
        if let Some(l) = next.session.live.as_ref().filter(|l| l.applied) {
            next.dispatch(Command::Preview(l.params.clone()))?;
        }
        next.refresh_falloff_primitives();
        *self = next;
        Ok(())
    }

    fn remap_falloff_stamps(&mut self, added: &[(Falloff, MixMode)]) {
        let old = &self.added_falloffs;
        if self.falloff_stamps.is_empty() || old == added {
            return;
        }
        if old.len() == added.len() {
            let mut changed = old.iter().zip(added).filter(|(a, b)| a != b);
            if let Some((a, b)) = changed.next()
                && std::mem::discriminant(&a.0) == std::mem::discriminant(&b.0)
                && changed.next().is_none()
            {
                // An in-place settings edit keeps the layer's paint.
                return;
            }
        }

        let mut new_indices = vec![None; old.len()];
        let mut claimed = vec![false; added.len()];
        // Match full entries first so Mix Mode can distinguish otherwise
        // identical falloffs. A second pass also allows Mix Mode edits.
        for match_mix in [true, false] {
            for (previous, new_index) in old.iter().zip(&mut new_indices) {
                if new_index.is_none()
                    && let Some(index) = added.iter().enumerate().position(|(i, layer)| {
                        !claimed[i]
                            && previous.0 == layer.0
                            && (!match_mix || previous.1 == layer.1)
                    })
                {
                    *new_index = Some(index);
                    claimed[index] = true;
                }
            }
        }
        use crate::uv_pipe::UV_STAMP_LAYER;
        self.falloff_stamps = std::mem::take(&mut self.falloff_stamps)
            .into_iter()
            .filter_map(|((layer, item), weights)| {
                let (offset, layer) = match layer.checked_sub(UV_STAMP_LAYER) {
                    Some(uv_layer) => (UV_STAMP_LAYER, uv_layer),
                    None => (0, layer),
                };
                let new_layer = if layer == 0 {
                    0
                } else {
                    new_indices.get(layer - 1).copied().flatten()? + 1
                };
                Some(((offset + new_layer, item), weights))
            })
            .collect();
    }
}
