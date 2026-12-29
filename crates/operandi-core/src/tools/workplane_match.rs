//! Set to Work Plane (MWP-01..53). The destination is a scene frame.
use super::drop_action::matched_world;
use crate::editor::{Command, Editor};
use crate::scene_items::center_pivot::{
    CenterEdit, frame, set_center, set_pivot, validate_targets,
};
use crate::{DropAction, Mode, Result};
use glam::DMat4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    Selection,
    Item,
    Center,
    Pivot,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MatchPart {
    Position,
    Rotation,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchWorkplane {
    pub subject: Subject,
    pub part: MatchPart,
}

impl MatchPart {
    fn action(self) -> DropAction {
        match self {
            Self::Position => DropAction::MatchPosition,
            Self::Rotation => DropAction::MatchRotation,
        }
    }

    fn label(self) -> &'static str {
        match self {
            Self::Position => "To Work Plane Position",
            Self::Rotation => "To Work Plane Rotation",
        }
    }
}

/// UIC-160: the Setup form, input map, typed commands and bridge all build
/// this same scene edit (UIC-225: undoable).
pub(crate) fn command(subject: Subject, part: MatchPart) -> Command {
    Command::MatchWorkplane(MatchWorkplane { subject, part })
}

impl Editor {
    pub(crate) fn match_workplane(&mut self, edit: MatchWorkplane) -> Result<()> {
        let mode = self.scene.selection.mode;
        let subject = match (edit.subject, mode) {
            (Subject::Selection, Mode::Center) => Subject::Center,
            (Subject::Selection, Mode::Pivot) => Subject::Pivot,
            (subject, _) => subject,
        };
        let mut targets = self.scene.selected_items();
        if subject == Subject::Selection && !mode.is_item_selection() {
            let selection = &self.scene.selection;
            let stack = selection.on_stack.as_deref().map(|s| {
                let selected = match selection.mode {
                    Mode::Vertex => !s.vertices.is_empty(),
                    Mode::Edge => !s.edges.is_empty(),
                    Mode::Polygon => !s.faces.is_empty(),
                    Mode::Item | Mode::Center | Mode::Pivot => false,
                };
                (s.item, selected)
            });
            targets.retain(|&id| {
                stack
                    .filter(|&(item, _)| item == id)
                    .map_or_else(|| has_components(selection, id), |(_, selected)| selected)
            });
        }
        if targets.is_empty() {
            return Ok(());
        }
        self.require_idle()?;
        if matches!(subject, Subject::Center | Subject::Pivot) {
            validate_targets(&self.scene, &targets)?;
        } else {
            self.scene.refuse_locked(&targets)?;
        }
        targets.sort_by_key(|&id| crate::item_transform_ops::depth(&self.scene, id));
        let before = &self.scene;
        let plane = &before.workplane;
        let destination = if plane.fixed {
            if !plane.is_valid() {
                return Err("Invalid work plane".into());
            }
            crate::item_shear::placed(plane.frame(), plane.center)
        } else {
            // MWP-04, provisional for a tilted view. Automatic matching
            // uses world axes, independent of which viewport has focus.
            DMat4::IDENTITY
        };
        let mut next = before.clone();
        for id in targets {
            // Read each target before changing any of its ancestors.
            let source = if subject == Subject::Pivot {
                frame(before, id, Mode::Pivot)?
            } else {
                before.world_matrix(id)?
            };
            if edit.part == MatchPart::Rotation && !invertible(source) {
                return Err("Cannot match rotation with a flat item transform".into());
            }
            let world = matched_world(edit.part.action(), source, destination);
            match subject {
                Subject::Center => set_center(&mut next, id, world, CenterEdit::Command)?,
                Subject::Pivot => set_pivot(&mut next, id, world)?,
                Subject::Selection | Subject::Item => next.set_matched_world(id, world)?,
            }
        }
        if next != *before {
            let before = std::mem::replace(&mut self.scene, next);
            if subject == Subject::Pivot {
                self.record_pivot_edit(edit.part.label().into(), before);
            } else {
                self.record(edit.part.label().into(), before);
            }
        }
        Ok(())
    }
}

fn has_components(selection: &crate::Selection, id: u64) -> bool {
    match selection.mode {
        Mode::Vertex => !selection.vertices_of(id).is_empty(),
        Mode::Edge => !selection.edges_of(id).is_empty(),
        Mode::Polygon => !selection.faces_of(id).is_empty(),
        Mode::Item | Mode::Center | Mode::Pivot => false,
    }
}

fn invertible(matrix: DMat4) -> bool {
    matrix.is_finite() && matrix.inverse().is_finite()
}
