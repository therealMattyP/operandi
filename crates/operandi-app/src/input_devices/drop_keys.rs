//! Q and Esc, the way out of any tool and any selection (Jason,
//! 2026-11-21, from the Model the Mug tutorial). Shared by every tool;
//! nothing here knows a tool.
//!
//! - SC-078, UIC-24, UIC-66: Q (the input map's Drop) drops the active
//!   tool, wherever the pointer is. A Tool Properties number field that
//!   holds the keyboard no longer swallows it: no number, unit or
//!   expression has a Q in it, so the field confirms what was typed (as
//!   Enter would, UIC-51) and the tool drops. A value the field refuses
//!   keeps the field and its error, and the tool stays. Words fields
//!   (names) still take the letter.
//! - SC-080: Esc cancels the current operation first, else drops the
//!   selection. The order, one step per press: a field being edited
//!   cancels its edit (UIC-51, in the field); an open menu, pie or
//!   popover closes; a drag in progress cancels; the background
//!   constraint and the falloff clear (their own rules); then, over a 3D
//!   view, Esc drops the active tool like Q (UIC-24, UIC-66; Create's
//!   scratch points are cancelled instead); with no tool on, it drops
//!   the selection of the selection mode ("Drop Selection", which the
//!   input map holds, so it can be rebound), or, when that is empty,
//!   every selected item and material row (ESC-01/02). The tool drop follows SS-U03's
//!   factory-map rule: moving or unbinding Drop Cube, or putting another
//!   action on Esc, turns it off.
//! - ESC-07: Esc acts over a 3D view, the Items list, the Shader Tree and
//!   Properties (`escape_acts_here`); other panels keep their own Esc.
use crate::*;

impl Operandi {
    /// For a tool the input map's Drop doesn't reach (a paint tool, the UV
    /// Split and Sew brush): takes this frame's Drop chord, or plain Esc over
    /// a view on the factory map (SC-078, SC-080, UIC-24), and says whether
    /// it was pressed. A focused field, a menu or a modal dialog keeps the
    /// key.
    pub(crate) fn take_side_tool_drop_key(&self, ctx: &Context) -> bool {
        if ctx.memory(|m| m.focused().is_some())
            || egui::Popup::is_any_open(ctx)
            || self.has_modal()
        {
            return false;
        }
        let drop_chord = self.bindings.get("Drop").cloned().unwrap_or_default();
        let escape_drops = self.escape_is_factory_drop() && self.escape_acts_here(ctx);
        let hit = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if (!drop_chord.is_empty()
                    && input::matches_chord(&drop_chord, *key, *modifiers))
                    || (escape_drops && *key == Key::Escape && modifiers.is_none()) =>
                {
                    Some((*modifiers, *key))
                }
                _ => None,
            })
        });
        let Some((modifiers, key)) = hit else {
            return false;
        };
        ctx.input_mut(|i| i.consume_key(modifiers, key));
        ctx.request_repaint();
        true
    }

    /// Start of a frame, before anything draws: the Drop chord pressed in
    /// a Tool Properties number field confirms the field and hands the
    /// keyboard back, so `keyboard` drops the tool this same frame. The
    /// letter never reaches the field.
    pub(crate) fn drop_key_in_tool_field(&mut self, ctx: &Context) {
        let Some(id) = ctx.memory(|m| m.focused()) else {
            return;
        };
        let side_tool =
            self.draw.is_some() || self.utility.is_some() || self.sculpt.brush.is_some();
        if self.field_focus != Some(id)
            || self.field_focus_words
            || !(self.tool_is_armed() || side_tool)
        {
            return;
        }
        let chord = self.bindings.get("Drop").cloned().unwrap_or_default();
        if chord.is_empty() {
            return;
        }
        let hit = ctx.input(|i| {
            i.events.iter().find_map(|event| match event {
                Event::Key {
                    key,
                    pressed: true,
                    repeat: false,
                    modifiers,
                    ..
                } if input::matches_chord(&chord, *key, *modifiers) => Some(*key),
                _ => None,
            })
        });
        let Some(key) = hit else {
            return;
        };
        // The letter the key would type, so the field never sees it.
        let letter = key.name().to_lowercase();
        ctx.input_mut(|i| {
            i.events
                .retain(|e| !matches!(e, Event::Text(t) if t.to_lowercase() == letter))
        });
        if !self.confirm_fields() {
            // Refused: the field keeps the keyboard and shows why; the key
            // is spent so the tool stays as it was.
            ctx.input_mut(|i| {
                i.events
                    .retain(|e| !matches!(e, Event::Key { key: k, pressed: true, .. } if *k == key))
            });
            return;
        }
        ctx.memory_mut(|m| m.surrender_focus(id));
    }

    /// Esc this frame took the keyboard from a text field (egui lets go of
    /// the focus before anything draws), so the press is the field's: it
    /// cancels the edit (UIC-51) and drops neither the tool nor the
    /// selection.
    pub(crate) fn escape_left_a_field(&self, ctx: &Context) -> bool {
        ctx.input(|i| i.key_pressed(Key::Escape))
            && ctx.memory(|m| {
                m.focused().is_none()
                    && self
                        .field_focus
                        .iter()
                        .chain(&self.text_editors)
                        .any(|&id| m.had_focus_last_frame(id))
            })
    }

    /// "Drop Selection" (`select.drop`, Esc with no tool on): clears one
    /// layer per press (ESC-01/02). The selection of the selection mode goes
    /// first; when it is empty, every selected item and Shader Tree row goes
    /// at once, as one undo step (ESC-10). The mode stays, and VP-04 keeps
    /// the last mesh active.
    pub(crate) fn drop_selection_layer(&mut self) {
        let before = self.editor.scene.selection.clone();
        if !before.mode.is_item_selection()
            && (!self.run_ok(Command::ClearSelection) || self.editor.scene.selection != before)
        {
            return;
        }
        let rows = self.shading.has_selected_rows();
        if before.item.is_none() && before.also.is_empty() && !rows {
            return;
        }
        if self.run_ok(Command::DropItems { rows }) && rows {
            let scene = self.scenes.active_tab().id;
            let mark = self.editor.undo_step_mark();
            self.shading.drop_rows(scene, mark);
        }
    }

    /// After Undo or Redo: the Shader Tree's selection isn't in the scene,
    /// so the rows a Drop Items step took come back, or go again, with it.
    pub(crate) fn follow_dropped_rows(&mut self, undone: bool) {
        // The step that just ran is the next one the other way.
        let mark = if undone {
            self.editor.redo_step_mark()
        } else {
            self.editor.undo_step_mark()
        };
        let scene = self.scenes.active_tab().id;
        self.shading.follow_dropped_rows(scene, mark, undone);
    }

    /// A tool is on that Q and Esc drop (the input map's `live` context).
    pub(crate) fn tool_is_armed(&self) -> bool {
        self.editor_tool_active() || self.edge_click.is_some() || self.vertex_weld
    }

    /// Plain Esc over a view drops the active tool, by the rule SS-U03
    /// set for Smooth Shift: only on the factory map, that is while Drop
    /// Cube still has its factory chord (Esc) and no other action is on
    /// Esc, available or not. Unbinding or moving Drop Cube turns it off.
    pub(crate) fn escape_drops_tool(&self) -> bool {
        self.tool_is_armed() && self.escape_is_factory_drop()
    }

    /// The factory-map half of [`Self::escape_drops_tool`], for tools that
    /// aren't armed editor tools (a paint tool, #488).
    pub(crate) fn escape_is_factory_drop(&self) -> bool {
        let factory = input::ACTIONS
            .iter()
            .find(|(a, _)| *a == "Drop Cube")
            .map(|(_, c)| *c);
        self.bindings.get("Drop Cube").map(String::as_str) == factory
            && !self.bindings.iter().any(|(action, chord)| {
                !matches!(action.as_str(), "Drop" | "Drop Cube" | "Drop Selection")
                    && input::matches_chord(chord, Key::Escape, Modifiers::NONE)
            })
    }
}
