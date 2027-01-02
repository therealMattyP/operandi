//! Render Selected (Shift+F9) and Render Visible (Cmd+F9), measured
//! 2026-12-22 (shortcut answers, third pass, item 2 and its follow-up).
//! Render Selected shows only the selected meshes and the copies of the
//! selected Replicators, hidden ones too; every other mesh is gone, with no
//! shadow or reflection. Lights and the environment stay as in any render,
//! so with nothing to show selected the picture is the environment alone.
//! Render Visible is the plain render. Neither changes the scene.
use crate::Operandi;
use crate::command_handlers::{Commands, NO_CYCLES, on};
use operandi_core::command_runtime::CommandState;
use operandi_core::evaluate::Purpose;
use operandi_core::scene::Scene;
use operandi_core::{Editor, Result};
use operandi_cycles::{Picture, RenderMesh};
use std::collections::BTreeSet;

/// The meshes a final render of the evaluated `scene` shows: the visible
/// ones, or those of the items in `only`, made for `picture`.
pub(crate) fn meshes_of(
    scene: &Scene,
    only: Option<&BTreeSet<u64>>,
    picture: Picture,
) -> Result<Vec<RenderMesh>> {
    operandi_cycles::scene_meshes_for(scene, true, only, picture)
}

/// [`meshes_of`] the scene at its current time.
pub(crate) fn meshes_now(
    editor: &Editor,
    only: Option<&BTreeSet<u64>>,
    picture: Picture,
) -> Result<Vec<RenderMesh>> {
    match only {
        Some(ids) => meshes_of(&editor.evaluated_only(ids, None), only, picture),
        None => meshes_of(&editor.evaluated(Purpose::Final), None, picture),
    }
}

impl Operandi {
    /// Shift+F9. While a render runs, the Render window comes forward, as
    /// for F9.
    fn render_selected(&mut self) {
        if !self.render.busy() {
            self.render.only = Some(self.editor.scene.selected_items().into_iter().collect());
        }
        self.render_key();
        // A render that never got as far as its meshes leaves nothing for
        // the next one.
        self.render.only = None;
    }
}

/// The render commands are greyed in a build without Cycles.
pub(crate) fn answers(r: &mut Commands) {
    for name in ["render", "Render Selected", "Render Visible"] {
        r.answer(name, |_, _| {
            CommandState::unless(crate::unavailable::unless(
                operandi_cycles::available(),
                NO_CYCLES,
            ))
        })
        .unwrap_or_else(|e| panic!("{e}"));
    }
}

pub(crate) fn register(r: &mut Commands) {
    on(r, &["render selected"], |a, _| a.render_selected());
    on(r, &["render visible"], |a, _| a.render_key());
}
