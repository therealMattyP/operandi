//! A double-click on an Instancer copy picks that copy alone (RP2-Q13,
//! `operandi_core::duplication::copy_pick`): Move, Rotate and Scale then
//! move it instead of the Instancer, and Detach Selected makes it a real
//! item. Shift+double-click adds a copy or takes it out again. A single
//! click still selects the whole Instancer (`click_at`).
use super::*;

impl Operandi {
    /// The second press of a double-click on a copy picks it; any other
    /// press is remembered as a possible first one and falls through.
    pub(super) fn copy_double_click(
        &mut self,
        pos: Pos2,
        r: Rect,
        mods: Modifiers,
        now: f64,
        delay: f64,
    ) -> Option<input::GestureKind> {
        if self.editor.scene.selection.mode != Mode::Item {
            self.last_copy_press = None;
            return None;
        }
        let first = self.last_copy_press.replace((now, pos));
        let (first_time, first_pos) = first?;
        if mods.ctrl
            || mods.alt
            || mods.command
            || mods.mac_cmd
            || now - first_time > delay
            || first_pos.distance(pos) > EDGE_DOUBLE_CLICK_DISTANCE
        {
            return None;
        }
        // Picked only on the second press, so an ordinary click costs no
        // extra pick.
        let (rep, Some(id)) = self.pick_replica_copy(pos, r)? else {
            return None;
        };
        // A third press starts over.
        self.last_copy_press = None;
        if self.run_ok(Command::PickInstanceCopies {
            item: rep,
            ids: vec![id],
            add: mods.shift,
        }) {
            let count = self
                .editor
                .scene
                .selection
                .picked_copies()
                .map_or(0, |p| p.ids.len());
            self.status = format!(
                "Picked copies: {count}. Move, Rotate and Scale move them; \
                 click elsewhere to go back to the whole Instancer"
            );
        }
        Some(input::GestureKind::Blocked)
    }
}
