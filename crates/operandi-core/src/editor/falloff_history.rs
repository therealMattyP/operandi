//! Undo for the transient tool falloff. Mesh Stack falloffs are scene data.
use crate::tools::mid_tool_undo::TweakState;
use crate::{Command, Editor, Falloff, LinearFalloff, MixMode, RadialFalloff, Result, Scene};
use std::collections::BTreeMap;
use std::sync::Arc;

pub(crate) const LABEL: &str = "Edit Falloff";

#[derive(Clone, PartialEq)]
pub(crate) struct FalloffState {
    field: Option<Falloff>,
    added: Vec<(Falloff, MixMode)>,
    mix: MixMode,
    element: Option<crate::TweakGrab>,
    stamps: BTreeMap<(usize, u64), Arc<Vec<f64>>>,
    path: Vec<glam::DVec3>,
    outline: Arc<Vec<glam::DVec2>>,
    image: Option<(String, Arc<crate::GrayImage>)>,
    linear: LinearFalloff,
    radial: RadialFalloff,
}

impl FalloffState {
    pub(crate) fn capture(editor: &Editor) -> Self {
        Self {
            field: editor.spatial_falloff,
            added: editor.added_falloffs.clone(),
            mix: editor.spatial_falloff_mix,
            element: editor.falloff_element,
            stamps: editor.falloff_stamps.clone(),
            path: editor.falloff_path.clone(),
            outline: editor.falloff_outline.clone(),
            image: editor.falloff_image.clone(),
            linear: editor.linear_falloff_preset,
            radial: editor.radial_falloff_preset,
        }
    }

    pub(crate) fn restore(&self, editor: &mut Editor) {
        editor.spatial_falloff = self.field;
        editor.added_falloffs = self.added.clone();
        editor.spatial_falloff_mix = self.mix;
        editor.falloff_element = self.element;
        editor.falloff_stamps = self.stamps.clone();
        editor.falloff_path = self.path.clone();
        editor.falloff_outline = self.outline.clone();
        editor.falloff_image = self.image.clone();
        editor.linear_falloff_preset = self.linear;
        editor.radial_falloff_preset = self.radial;
        editor.remember_tool_curves();
    }
}

#[derive(Clone, PartialEq)]
pub struct FalloffChange {
    pub(crate) before: Arc<FalloffState>,
    pub(crate) after: Arc<FalloffState>,
}

#[derive(Clone, PartialEq)]
pub(crate) struct FalloffEdit {
    before: Arc<FalloffState>,
    scene: Scene,
    tweak: Option<TweakState>,
}

impl Editor {
    /// UIC-53. Keep one starting snapshot for a multi-field change or
    /// a held gesture. The caller that opens it owns its completion.
    pub fn begin_falloff_edit(&mut self) -> bool {
        if self.history.falloff_edit.is_some() {
            return false;
        }
        let before = Arc::new(FalloffState::capture(self));
        self.history.falloff_edit = Some(Arc::new(FalloffEdit {
            tweak: self.falloff_tweak_snapshot(before.clone()),
            before,
            scene: self.scene.clone(),
        }));
        true
    }

    pub fn finish_falloff_edit(&mut self) {
        let Some(edit) = self.history.falloff_edit.take().map(Arc::unwrap_or_clone) else {
            return;
        };
        let after = Arc::new(FalloffState::capture(self));
        if edit.before == after {
            return;
        }
        if let Some(tweak) = edit.tweak {
            // #743: store the matching mesh preview and repeat state in the
            // same in-tool step as the falloff settings.
            self.keep_falloff_tweak(tweak);
        } else {
            self.record_step(
                LABEL.into(),
                edit.scene,
                Some(FalloffChange {
                    before: edit.before,
                    after,
                }),
            );
        }
    }

    /// Soft Drag places its center as part of the transform press, like
    /// an Element pick. The placement itself is not a falloff edit.
    pub fn forget_falloff_edit(&mut self) {
        self.history.falloff_edit = None;
    }

    /// The painted weight of point `v` before the stroke under way.
    pub fn weight_before_stroke(&self, layer: usize, item: u64, v: usize) -> f64 {
        self.history
            .falloff_edit
            .as_ref()
            .and_then(|edit| edit.before.stamps.get(&(layer, item)))
            .and_then(|weights| weights.get(v))
            .copied()
            .unwrap_or(0.)
    }

    pub fn falloff_edit_pending(&self) -> bool {
        self.history.falloff_edit.is_some()
    }

    pub fn cancel_falloff_edit(&mut self) -> Result<()> {
        if let Some(edit) = self.history.falloff_edit.take().map(Arc::unwrap_or_clone) {
            if let Some(tweak) = edit.tweak {
                self.restore_snapshot(tweak)?;
            } else {
                edit.before.restore(self);
            }
            self.revision = self.revision.wrapping_add(1);
        }
        Ok(())
    }

    pub(super) fn dispatch_falloff_edit(&mut self, cmd: Command) -> Result<()> {
        let reweight =
            self.session.last_transform_step.is_some() && self.falloff_edit_changes_weights(&cmd);
        // Element picks are transform input, like picking the action center.
        let tracked = !matches!(&cmd, Command::FalloffElementPick(_));
        let started = tracked && self.begin_falloff_edit();
        if tracked {
            // The nested Preview belongs to the falloff edit, including
            // when it changes the mesh without changing the tool fields.
            self.without_preview_tweak(|editor| editor.dispatch_falloff(cmd))?;
        } else {
            self.dispatch_falloff(cmd)?;
        }
        if reweight {
            self.reapply_transform_falloff()?;
        }
        self.remember_tool_curves();
        if started && !self.session.tweak_held {
            self.finish_falloff_edit();
        }
        Ok(())
    }
}
