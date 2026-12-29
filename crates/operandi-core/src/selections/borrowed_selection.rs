//! One command on the selection turned into another type (Find's "Convert
//! To" rows, the maintainer, 2026-12-25): a command that doesn't work out
//! its own elements (`selection_inference.rs`) runs on borrowed ones, and
//! the user gets the selection and mode they had back afterwards. The rule
//! for what a selection turns into is selection inference's own: polygons
//! give their outline, or every edge when they have none.
//!
//! Nothing here records an undo step. The steps the command records while
//! the selection is borrowed go from and back to the user's own selection.
use crate::selection_inference::{edges_from, points_from};
use crate::{Editor, Mode, Result, Selection};

/// The selection to put back, and what stood in for it.
#[derive(Clone, Debug)]
pub struct BorrowedSelection {
    from: Mode,
    target: Mode,
    saved: Selection,
    /// Undo steps recorded after this belong to the command.
    mark: u64,
}

/// What a selection turns into, before anything changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Conversion {
    /// Elements selected now, over every active mesh.
    pub selected: usize,
    /// Elements they give.
    pub made: usize,
    /// Some polygons had no outline, so they give every edge.
    pub every_edge: bool,
}

fn is_component(mode: Mode) -> bool {
    matches!(mode, Mode::Vertex | Mode::Edge | Mode::Polygon)
}

/// The polygons of `mesh` whose points (`from` Vertex) or edges are all
/// selected, the rule of Convert to Polygons.
fn whole_polygons(
    mesh: &crate::Mesh,
    from: Mode,
    c: &crate::multi_active::ComponentSelection,
) -> usize {
    if from == Mode::Vertex {
        let mut picked = vec![false; mesh.vertices.len()];
        for &v in &c.vertices {
            if let Some(p) = picked.get_mut(v as usize) {
                *p = true;
            }
        }
        let whole = |f: &&crate::Face| f.vertices.iter().all(|&v| picked[v as usize]);
        return mesh.faces.iter().filter(whole).count();
    }
    let picked: crate::fxhash::FxHashSet<(u32, u32)> = c.edges.iter().copied().collect();
    let whole = |f: &&crate::Face| {
        let n = f.vertices.len();
        (0..n).all(|i| {
            let (a, b) = (f.vertices[i], f.vertices[(i + 1) % n]);
            picked.contains(&(a.min(b), a.max(b)))
        })
    };
    mesh.faces.iter().filter(whole).count()
}

impl Editor {
    /// What the current selection gives as `target` elements.
    pub fn conversion_to(&self, target: Mode) -> Conversion {
        let selection = &self.scene.selection;
        let from = selection.mode;
        let mut all = Conversion::default();
        if !is_component(from) || !is_component(target) {
            return all;
        }
        let ids = selection.item.into_iter();
        for id in ids.chain(selection.others.keys().copied()) {
            let Some(item) = self.scene.item(id) else {
                continue;
            };
            let c = selection.clone().take_components(id);
            all.selected += c.count(from);
            if c.count(from) == 0 {
                continue;
            }
            let protection = crate::Protection::of(&item.mesh, &item.elements);
            let shown = |v: u32| {
                protection
                    .as_ref()
                    .is_none_or(|p| !p.vertex_hidden.get(v as usize).copied().unwrap_or(false))
            };
            match target {
                Mode::Vertex => all.made += points_from(&item.mesh, from, &c, shown).len(),
                Mode::Edge => {
                    let (edges, every) =
                        edges_from(&item.mesh, from, &c, |(a, b)| shown(a) && shown(b));
                    all.made += edges.len();
                    all.every_edge |= every;
                }
                _ => all.made += whole_polygons(&item.mesh, from, &c),
            }
        }
        all
    }

    /// Selects the points or edges the current selection gives and switches
    /// to their mode, until [`Self::return_selection`]. Only with no tool
    /// open: a tool keeps its own copy of the selection.
    pub fn borrow_selection(&mut self, target: Mode) -> Result<BorrowedSelection> {
        let from = self.scene.selection.mode;
        if !is_component(from) || !matches!(target, Mode::Vertex | Mode::Edge) || from == target {
            return Err(
                "Only a point, edge or polygon selection turns into points or edges".into(),
            );
        }
        self.require_idle()?;
        let borrowed = BorrowedSelection {
            from,
            target,
            saved: self.scene.selection.clone(),
            mark: self.history_mark(),
        };
        self.convert_selection(from, target);
        self.scene.selection.mode = target;
        Ok(borrowed)
    }

    /// Puts the user's selection and mode back, where its elements still
    /// exist. Left alone when the command (or the user meanwhile) went to
    /// another mode or mesh: that selection is newer.
    pub fn return_selection(&mut self, borrowed: BorrowedSelection) {
        let now = &self.scene.selection;
        let moved_on = now.mode != borrowed.target || now.item != borrowed.saved.item;
        let steps = self.steps_since(borrowed.mark);
        if !moved_on {
            if steps == 0 {
                self.scene.selection = borrowed.saved.clone();
            } else {
                self.restore_source(borrowed.from, &borrowed.saved);
            }
        }
        if steps == 0 {
            return;
        }
        let undo = &mut self.history.undo;
        let first = undo.len() - steps;
        std::sync::Arc::make_mut(&mut undo[first]).before.selection = borrowed.saved;
        if !moved_on && let Some(last) = undo.last_mut() {
            std::sync::Arc::make_mut(last).after.selection = self.scene.selection.clone();
        }
    }
}
