//! Whose bend DForm's handles show (`bend_box_view.rs`): the live tool's,
//! or the DForm step's that is picked in the Mesh Stack
//! (`operandi_core::meshop_bend_box`; Jason, 2026-12-30). The tool's box is
//! in the world and a step's in its mesh's own space.
use super::pointer_press_gesture::ctrl_only;
use super::*;
use operandi_core::BendBoxOptions;
use operandi_core::mesh_stack_editor::OpRef;
use operandi_core::meshop_bend_box::{BEND_BOX_ID, changes_to, options_of};

/// Where the settings came from and go back to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum BendHome {
    Tool,
    /// A step, with the number that makes one undo step of a drag (SAFE-13).
    Step {
        op: OpRef,
        gesture: u64,
    },
}

/// The bend whose handles show.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShownBend {
    pub options: BendBoxOptions,
    /// From the space of `options` to the world.
    pub world: glam::DMat4,
    pub home: BendHome,
}
impl ShownBend {
    /// A point of the settings' space, in the world.
    pub fn in_view(&self, p: DVec3) -> DVec3 {
        self.world.transform_point3(p)
    }
    /// [`BendBoxOptions::on_curve`] in the world.
    pub fn on_curve(&self, share: f64, out: DVec3) -> DVec3 {
        self.in_view(self.options.on_curve(share, out))
    }
    /// The middle of ring `index` in the world.
    pub fn ring_middle(&self, index: usize) -> DVec3 {
        self.on_curve(self.options.rings.list[index].at, DVec3::ZERO)
    }
    /// How long one of the settings' metres is in the world; the mean where
    /// the item is stretched.
    pub fn scale(&self) -> f64 {
        self.world.determinant().abs().cbrt()
    }
}

impl Operandi {
    /// The live DForm's settings, or the picked DForm step's when no tool
    /// is on.
    pub(crate) fn shown_bend(&self) -> Option<ShownBend> {
        if let Some(live) = &self.editor.session.live {
            return (live.tool == Tool::BendBox && !self.editor.is_armed()).then(|| ShownBend {
                options: live.params.bend_box.clone(),
                world: glam::DMat4::IDENTITY,
                home: BendHome::Tool,
            });
        }
        if self.editor.session.has_active_task() || !self.handle_preferences.unselected_shown() {
            return None;
        }
        let op = self.picked_mesh_op()?;
        let item = self.editor.scene.item(op.item)?;
        let ops = &item.mesh_stack.as_ref()?.ops;
        let step = ops.iter().find(|o| o.id == op.op)?;
        if step.kind.type_id() != BEND_BOX_ID {
            return None;
        }
        let world = self.editor.scene.world_matrix(op.item).ok()?;
        Some(ShownBend {
            options: options_of(&step.kind.values()).ok()?,
            world,
            home: BendHome::Step {
                op,
                gesture: crate::colour_field::next_gesture(),
            },
        })
        .filter(|b| b.scale() > 0. && b.world.is_finite())
    }

    /// Gives the bend at `home` the settings `o`. False when they were
    /// refused; the status line then says why.
    pub(crate) fn set_bend(&mut self, home: BendHome, o: BendBoxOptions) -> bool {
        let done = match home {
            BendHome::Tool => {
                let Some(mut params) = self.editor.session.live.as_ref().map(|l| l.params.clone())
                else {
                    return false;
                };
                params.bend_box = o;
                self.run_ok(Command::Preview(params))
            }
            BendHome::Step { op, gesture } => {
                let previous = self.editor.history.undo_fold.replace(gesture);
                let values = changes_to(&o);
                let done = self.run_ok(Command::MeshOpSet { op, values });
                self.editor.history.undo_fold = previous;
                done
            }
        };
        if done {
            self.clear_fields();
        }
        done
    }

    /// A press on a handle of the picked DForm step; `None` off them.
    pub(super) fn bend_step_press(
        &mut self,
        press: &super::pointer_press::Press,
    ) -> Option<input::GestureKind> {
        let modifiers = press.modifiers;
        if !(modifiers.is_none() || ctrl_only(modifiers))
            || !matches!(self.shown_bend()?.home, BendHome::Step { .. })
        {
            return None;
        }
        let (pos, r) = (press.pos, press.r);
        self.bend_curve_double_click(
            pos,
            r,
            modifiers,
            press.press_time,
            press.double_click_delay,
        )
        .or_else(|| {
            self.bend_box_hit(pos, r)?;
            Some(self.begin_bend_box(pos, r))
        })
    }
}
