//! Selecting on a Mesh Stack's result (MSS-30..33, meshop selections
//! build step 6).
//!
//! A mesh with a stack shows its result, and its own component selection
//! numbers its Base Mesh, so outside Edit Base Mesh it keeps none
//! (SAFE-06). This adds a second selection that numbers the stack's
//! geometry at one **level**: an op row's result (up to and including
//! that op), or the whole stack's when no op row of the mesh is selected
//! (MSS-31; the Base Mesh row counts as none, MSS-Q05). It lives in `Selection::on_stack`, so undo and
//! redo carry it like any selection, and it remembers its level and the
//! element counts there (MSS-32).
//!
//! - In every mode, Item mode included (#2922), the viewport
//!   shows the current level and picks on it ([`Editor::stack_view_on`],
//!   read by `Editor::evaluated`).
//! - Selection commands aimed at that mesh run on a scratch copy whose
//!   mesh is the level's, and only the selection comes back
//!   ([`Editor::stack_select`]). Direct tools still never run on the
//!   result (MSS-33): they see an empty Base Mesh selection and SAFE-05
//!   refuses their edits.
//! - A selection made at another row is kept but not shown (MSS-32
//!   "remembered with its level"); new picks at this row start fresh.
//! - When the element counts at its level change, or its row is deleted,
//!   it is cleared with a one-line note ([`Editor::settle_stack_selection`]).
//! - A new op that takes a selection captures it as a Select by Index when
//!   the selection's level is the op's input (MSS-40..42, mesh_stack_editor.rs).
use crate::mesh_stack::MeshStack;
use crate::mesh_stack_editor::OpRow;
use crate::meshop_types::SelElement;
use crate::selections::multi_active::ComponentSelection;
use crate::selections::shared_list::SharedList;
use crate::{Command, Editor, Mesh, Mode, Result, Scene, Selection, Shared};
use std::borrow::Cow;

/// Which geometry of a stack a selection numbers (MSS-31).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StackLevel {
    /// An op row is selected: the result up to and including that op.
    Op(u64),
    /// No row of this mesh is selected: the whole stack's result.
    Top,
    /// A selection row of the bottom op is picked: the Base Mesh, the
    /// bottom op's input (MSS-98). Direct tools still need Edit Base Mesh
    /// (MSS-33, MSS-109).
    Base,
}

/// Components picked on a stack's geometry at one level (MSS-30..32).
#[derive(Clone, Debug, PartialEq)]
pub struct StackSelection {
    pub item: u64,
    pub level: StackLevel,
    /// Points, edges and polygons at `level` when it was made; a change
    /// clears it (MSS-32).
    pub counts: [usize; 3],
    pub vertices: SharedList<u32>,
    pub edges: SharedList<(u32, u32)>,
    pub faces: SharedList<u32>,
}
impl StackSelection {
    pub fn is_empty(&self) -> bool {
        self.vertices.is_empty() && self.edges.is_empty() && self.faces.is_empty()
    }
}

/// What [`Editor::stack_view_on`] puts into the shown scene: the active
/// mesh's geometry at its level and the selection made there.
pub(crate) struct StackView {
    item: u64,
    mesh: Shared<Mesh>,
    shown: Option<StackSelection>,
}

impl StackView {
    /// `scene` with the active mesh shown at its level (MSS-31).
    pub(crate) fn apply(self, scene: Cow<'_, Scene>) -> Cow<'_, Scene> {
        let mut out = scene.into_owned();
        if let Some(i) = out.item_mut(self.item) {
            i.mesh = self.mesh.into();
            // Lock and hide sets number the Base Mesh (SAFE-06).
            i.elements = Default::default();
        }
        show_picks(&mut out.selection, self.item, self.shown);
        Cow::Owned(out)
    }
}

/// Puts the picks made on `item`'s stack into `sel`, in place of its Base
/// Mesh ones.
fn show_picks(sel: &mut Selection, item: u64, picks: Option<StackSelection>) {
    let (vertices, edges, faces) = picks
        .map(|s| (s.vertices, s.edges, s.faces))
        .unwrap_or_default();
    sel.vertices = vertices;
    sel.edges = edges;
    sel.faces = faces;
    sel.others.remove(&item);
}

/// MSS-32's note.
pub const CLEARED_NOTE: &str = "Selection cleared: the stack below changed";

/// MSS-41: what the status line says when a new op can't take the
/// selection because it was made on another row.
pub const OTHER_LEVEL_NOTE: &str = "No Select by Index made: the selection was made on another row \
     of the stack (select at the row the new operation goes above)";

/// The points, edges and polygons of `mesh`, as [`StackSelection::counts`].
pub(crate) fn element_counts(mesh: &Mesh) -> [usize; 3] {
    [mesh.vertices.len(), mesh.edges().len(), mesh.faces.len()]
}

/// How many of `stack`'s ops run below geometry at `level`; `None` when
/// its op is gone.
pub fn ops_below(stack: &MeshStack, level: StackLevel) -> Option<usize> {
    match level {
        StackLevel::Op(op) => stack.index_of(op).map(|i| i + 1),
        StackLevel::Top => Some(stack.ops.len()),
        StackLevel::Base => Some(0),
    }
}

impl Editor {
    /// The level mesh `item` selects on now (MSS-31), or `None` when its
    /// components are its Base Mesh's: no stack, Edit Base Mesh (MSS-33),
    /// a skin-only stack (SK-42) or a splat stack.
    pub fn stack_level(&self, item: u64) -> Option<StackLevel> {
        let i = self.scene.item(item)?;
        let stack = i.mesh_stack.as_ref()?;
        if self.base_edit == Some(item) || crate::skin::only_skin(stack) || i.is_splats() {
            return None;
        }
        // MSS-102 (*provisional*, MSS-Q16): with Ghosted view off a picked
        // lower row doesn't isolate its level.
        if self.ghost_off.contains(&item) {
            return Some(StackLevel::Top);
        }
        // MSS-98: a picked selection row selects on its op's input.
        if let Some((r, _)) = self.picked_sel_row().filter(|(r, _)| r.item == item) {
            let at = stack.index_of(r.op)?;
            return Some(match at {
                0 => StackLevel::Base,
                _ => StackLevel::Op(stack.ops[at - 1].id),
            });
        }
        Some(match self.meshop_row.filter(|r| r.item == item) {
            Some(OpRow { op: Some(op), .. }) => StackLevel::Op(op),
            // The Base Mesh row (MSS-Q05): leaving Edit Base Mesh keeps
            // that row selected, and the view goes back to the result.
            _ => StackLevel::Top,
        })
    }

    /// MSS-103/108: whether the view shows `item` below its full result
    /// (a lower op row, a selection row's input, or Edit Base Mesh), so
    /// the full result is drawn as a ghost (unless Hide is on). With an
    /// empty stack the level is the result itself: no ghost.
    pub fn stack_ghosted(&self, item: u64) -> bool {
        let Some(stack) = self.scene.item(item).and_then(|i| i.mesh_stack.as_ref()) else {
            return false;
        };
        if stack.ops.is_empty() {
            return false;
        }
        if self.base_edit == Some(item) {
            return true;
        }
        match self.stack_level(item) {
            Some(StackLevel::Base) => true,
            Some(StackLevel::Op(op)) => stack.ops.last().is_some_and(|top| top.id != op),
            Some(StackLevel::Top) | None => false,
        }
    }

    /// #3080: tells the stacks which part of the active mesh's stack the
    /// view shows, so the steps above it wait. With `hide` off the finished
    /// result is drawn too, as a ghost, and nothing waits. `dragging` is as
    /// in [`Interaction`](crate::mesh_stack::Interaction).
    pub fn sync_shown_step(&self, hide: bool, dragging: bool) {
        let lower = |item: &u64| hide && self.stack_ghosted(*item);
        let shown = self.scene.selection.item.filter(lower).map(|item| {
            let level = self.stack_level(item);
            crate::mesh_stack::ShownStep {
                item,
                step: match level {
                    Some(StackLevel::Op(op)) => Some(op),
                    _ => None,
                },
                // Only a drag asks, so only then is the scene searched.
                read_elsewhere: dragging && self.stack_read_elsewhere(item),
            }
        });
        self.mesh_stack.set_shown_step(shown);
    }

    /// Whether another mesh's stack or an instance shows `item`'s result.
    fn stack_read_elsewhere(&self, item: u64) -> bool {
        let scene = &self.scene;
        scene.items.iter().filter(|i| i.id != item).any(|i| {
            let mut ops = i.mesh_stack.iter().flat_map(|s| &s.ops);
            ops.any(|o| o.live() && o.kind.links(scene).contains(&item))
                || scene
                    .instance_stack_source(i.id)
                    .is_some_and(|s| s.id == item)
        })
    }

    /// The Mesh Operations list's **Ghosted view** button (MSS-102) for
    /// `item`: on by default.
    pub fn ghosted_view(&self, item: u64) -> bool {
        !self.ghost_off.contains(&item)
    }

    /// Turn `item`'s Ghosted view on or off (MSS-102). List state, like
    /// the picked rows: not undone.
    pub fn set_ghosted_view(&mut self, item: u64, on: bool) {
        if on {
            self.ghost_off.remove(&item);
        } else {
            self.ghost_off.insert(item);
        }
    }

    /// `item`'s geometry at `level` and whether it is current (a
    /// background evaluation may still be running). `None` before the
    /// first result or when the level's op is gone.
    pub fn stack_level_mesh(&self, item: u64, level: StackLevel) -> Option<(Shared<Mesh>, bool)> {
        self.scene.item(item)?.mesh_stack.as_ref()?;
        // On the scene the view's stacks evaluate on (rig applied), so
        // this reuses the view's results instead of evaluating the stack
        // again unposed.
        self.level_mesh_on(&self.stack_scene(), item, level)
    }

    /// [`Self::stack_level_mesh`] on `base`, the scene the stacks
    /// evaluate on ([`Editor::stack_scene`]).
    fn level_mesh_on(
        &self,
        base: &Scene,
        item: u64,
        level: StackLevel,
    ) -> Option<(Shared<Mesh>, bool)> {
        let i = base.item(item)?;
        i.mesh_stack.as_ref()?;
        match level {
            StackLevel::Op(op) => self.mesh_stack.level(base, i, Some(op)),
            StackLevel::Top => self.mesh_stack.level(base, i, None),
            StackLevel::Base => Some((i.mesh.shared().clone(), true)),
        }
    }

    /// [`Self::stack_level_mesh`] with the ops' named groups kept: what
    /// a selection row at `level` resolves on (#731, Select by Previous
    /// Operation). The Base Mesh has none.
    pub(crate) fn stack_level_mesh_with_groups(
        &self,
        item: u64,
        level: StackLevel,
    ) -> Option<Shared<Mesh>> {
        let base = self.stack_scene();
        let i = base.item(item)?;
        i.mesh_stack.as_ref()?;
        match level {
            StackLevel::Op(op) => self.mesh_stack.level_with_groups(&base, i, Some(op)),
            StackLevel::Top => self.mesh_stack.level_with_groups(&base, i, None),
            StackLevel::Base => Some(i.mesh.shared().clone()),
        }
    }

    /// The active mesh's level and its geometry while a component mode
    /// selects on a stack (MSS-30/31).
    fn stack_view(&self) -> Option<(u64, StackLevel, Shared<Mesh>)> {
        if self.scene.selection.mode == Mode::Item {
            return None;
        }
        let item = self.scene.selection.item?;
        let level = self.stack_level(item)?;
        let (mesh, _) = self.stack_level_mesh(item, level)?;
        Some((item, level, mesh))
    }

    /// The selection on the stack that the viewport shows now: made on the
    /// active mesh at the current level, with that level's counts
    /// unchanged. `None` otherwise (a selection made at another row is
    /// kept but not shown, MSS-32).
    pub fn stack_selection(&self) -> Option<&StackSelection> {
        let s = self.scene.selection.on_stack.as_deref()?;
        if Some(s.item) != self.scene.selection.item || self.stack_level(s.item) != Some(s.level) {
            return None;
        }
        let (mesh, _) = self.stack_level_mesh(s.item, s.level)?;
        (element_counts(&mesh) == s.counts).then_some(s)
    }

    /// The components picked on mesh `item` as the viewport numbers them:
    /// on its Mesh Stack's geometry at the current level when it selects
    /// there (MSS-30/31), else on its own mesh. Whatever asks "what is
    /// selected?" to select more or less reads this, not
    /// `Scene::selection`, which numbers the Base Mesh.
    pub fn picked_components(&self, item: u64) -> ComponentSelection {
        let selection = &self.scene.selection;
        if selection.item == Some(item) && self.stack_level(item).is_some() {
            return self
                .stack_selection()
                .map(|s| ComponentSelection {
                    vertices: s.vertices.clone(),
                    edges: s.edges.clone(),
                    faces: s.faces.clone(),
                })
                .unwrap_or_default();
        }
        if selection.item == Some(item) {
            // Shared lists: no copy of a big selection.
            return ComponentSelection {
                vertices: selection.vertices.clone(),
                edges: selection.edges.clone(),
                faces: selection.faces.clone(),
            };
        }
        ComponentSelection {
            vertices: selection.vertices_of(item).to_vec().into(),
            edges: selection.edges_of(item).to_vec().into(),
            faces: selection.faces_of(item).to_vec().into(),
        }
    }

    /// How many components the selection mode has picked over every active
    /// mesh, as the viewport shows them: a mesh that selects on its Mesh
    /// Stack counts the picks made there, not its Base Mesh's (MSS-30).
    pub fn picked_count(&self) -> usize {
        let selection = &self.scene.selection;
        let primary = selection
            .item
            .map_or(0, |item| self.picked_components(item).count(selection.mode));
        let others = selection.others.values();
        primary + others.map(|c| c.count(selection.mode)).sum::<usize>()
    }

    /// The viewport's view of the scene (Display and Pick, AR-01): the active mesh
    /// with a stack shows, and is picked on, its geometry at the current
    /// row, with the selection made there (MSS-31). `None` when nothing
    /// changes. `base` is the scene
    /// the stacks evaluate on ([`Editor::stack_scene`]), so the level is
    /// read from the view's cached results, once ([`Self::stack_view`]
    /// and [`Self::stack_selection`] in one).
    /// `base_edit` is an item the caller shows as its Base Mesh.
    pub(crate) fn stack_view_on(&self, base: &Scene, base_edit: Option<u64>) -> Option<StackView> {
        let item = self
            .scene
            .selection
            .item
            .filter(|i| Some(*i) != base_edit)?;
        let level = self.stack_level(item)?;
        let (mesh, _) = self.level_mesh_on(base, item, level)?;
        let shown = self
            .scene
            .selection
            .on_stack
            .as_deref()
            .filter(|s| s.item == item && s.level == level && element_counts(&mesh) == s.counts)
            .cloned();
        Some(StackView { item, mesh, shown })
    }

    /// The active mesh as the 3D view shows it when that is a level of its
    /// Mesh Stack, with the selection made there: what the UV view draws
    /// and picks on (MSU-01, MSU-20, MSU-21). `None` when the view shows
    /// the mesh's own geometry. Empty before the first background result.
    pub fn active_on_stack(&self) -> Option<(Shared<Mesh>, Selection)> {
        let item = self.scene.selection.item?;
        self.stack_level(item)?;
        let (mesh, picks) = self
            .stack_view_on(&self.stack_scene(), None)
            .map(|v| (v.mesh, v.shown))
            .unwrap_or_default();
        let mut selection = self.scene.selection.clone();
        show_picks(&mut selection, item, picks);
        Some((mesh, selection))
    }

    /// MSS-30: a selection command aimed at the active mesh while it
    /// selects on its stack runs on a scratch copy of the editor whose
    /// mesh is the current level's; only the selection comes back, into
    /// `Selection::on_stack`. `None` when `cmd` isn't such a command.
    pub(crate) fn stack_select(&mut self, cmd: &Command) -> Option<Result<()>> {
        let (item, level, mesh) = self.stack_view()?;
        let aimed = match cmd {
            Command::Select { item: i, .. }
            | Command::SelectBetweenClick { item: i, .. }
            | Command::SelectionFill { item: i, .. }
            | Command::SelectEdgeLoop { item: i, .. }
            | Command::SelectConnectedPolygons { item: i, .. } => *i == item,
            // The UV view picks on the same level (MSU-20).
            Command::SelectUvCopy(click) => click.item == item,
            Command::Selection(_)
            | Command::ClearSelection
            | Command::SelectSymmetrical
            | Command::UseSelectionSet { .. }
            | Command::SelectPolygonSet(_)
            | Command::SelectPolygonIslands { .. }
            | Command::SelectUvEdgeLoop { .. }
            | Command::SelectUvIslands(_)
            | Command::RememberUvEdgePicks { .. }
            | Command::SelectTool(_) => true,
            _ => false,
        };
        aimed.then(|| self.stack_select_on(cmd.clone(), item, level, mesh))
    }

    fn stack_select_on(
        &mut self,
        cmd: Command,
        item: u64,
        level: StackLevel,
        mesh: Shared<Mesh>,
    ) -> Result<()> {
        self.require_idle()?;
        let start = self.stack_selection().cloned();
        let mut scratch = self.clone();
        // In the scratch copy the level's geometry is this mesh's own
        // (as in Edit Base Mesh), so the command doesn't come back here.
        scratch.base_edit = Some(item);
        scratch.selection_start = None;
        if let Some(i) = scratch.scene.item_mut(item) {
            i.mesh = mesh.clone().into();
            i.elements = Default::default();
        }
        let sel = &mut scratch.scene.selection;
        sel.on_stack = None;
        let (vertices, edges, faces) = start
            .map(|s| (s.vertices, s.edges, s.faces))
            .unwrap_or_default();
        sel.vertices = vertices;
        sel.edges = edges;
        sel.faces = faces;
        let label = match &cmd {
            Command::Selection(operation) => operation.label().to_string(),
            Command::ClearSelection => "Clear Selection".into(),
            _ => "Selection".into(),
        };
        let mut report = None;
        scratch.dispatch_inner(cmd, &mut report)?;
        let mut selection = scratch.scene.selection;
        if selection.item == Some(item) {
            let picked = StackSelection {
                item,
                level,
                counts: element_counts(&mesh),
                vertices: std::mem::take(&mut selection.vertices),
                edges: std::mem::take(&mut selection.edges),
                faces: std::mem::take(&mut selection.faces),
            };
            selection.on_stack = (!picked.is_empty()).then(|| Box::new(picked));
        }
        let before = self.scene.clone();
        self.scene.selection = selection;
        if self.selection_start.is_none() && self.scene != before {
            self.record_selection(label, before);
        }
        Ok(())
    }

    /// MSS-32: clears the selection on a stack when its mesh stopped being
    /// the active one or lost its stack, when its row was deleted, or when
    /// the element counts at its level changed. The last two leave
    /// [`CLEARED_NOTE`] in `stack_selection_note` for the status line.
    /// A level still evaluating in the background is checked later (the
    /// app calls this every frame).
    pub fn settle_stack_selection(&mut self) {
        let Some(s) = self.scene.selection.on_stack.as_deref() else {
            return;
        };
        let stack = self.scene.item(s.item).and_then(|i| i.mesh_stack.as_ref());
        let clear = if Some(s.item) != self.scene.selection.item {
            Some(false)
        } else {
            match stack {
                None => Some(true),
                Some(stack) if ops_below(stack, s.level).is_none() => Some(true),
                Some(_) => match self.stack_level_mesh(s.item, s.level) {
                    Some((mesh, true)) => (element_counts(&mesh) != s.counts).then_some(true),
                    // Still evaluating: look again later.
                    _ => None,
                },
            }
        };
        if let Some(note) = clear {
            self.scene.selection.on_stack = None;
            if note {
                self.stack_selection_note = Some(CLEARED_NOTE.into());
            }
        }
    }

    /// MSS-40/41: the elements of kind `element` selected on `item`'s stack,
    /// for a Select by Index on an op whose input is the result of the
    /// bottom `at` ops, with that geometry's count of them. `Ok(None)`
    /// when nothing of that kind is selected on the stack; `Err` with
    /// [`OTHER_LEVEL_NOTE`] when the selection was made at another level.
    pub(crate) fn picked_on_stack(
        &self,
        item: u64,
        element: SelElement,
        at: usize,
    ) -> std::result::Result<Option<(Vec<u32>, u32)>, &'static str> {
        let Some(s) = self.scene.selection.on_stack.as_deref() else {
            return Ok(None);
        };
        let Some(stack) = self
            .scene
            .item(item)
            .and_then(|i| i.mesh_stack.as_ref())
            .filter(|_| s.item == item)
        else {
            return Ok(None);
        };
        let Some((mesh, _)) = self.stack_level_mesh(item, s.level) else {
            return Ok(None);
        };
        if element_counts(&mesh) != s.counts {
            return Ok(None);
        }
        let picked: Vec<u32> = match (element, self.scene.selection.mode) {
            (SelElement::Polygon, Mode::Polygon) => s.faces.to_vec(),
            (SelElement::Point, Mode::Vertex) => s.vertices.to_vec(),
            (SelElement::Edge, Mode::Edge) => {
                let edges = mesh.edges();
                s.edges
                    .iter()
                    .filter_map(|&(a, b)| edges.binary_search(&(a.min(b), a.max(b))).ok())
                    .map(|i| i as u32)
                    .collect()
            }
            _ => return Ok(None),
        };
        if picked.is_empty() {
            return Ok(None);
        }
        if ops_below(stack, s.level) != Some(at) {
            return Err(OTHER_LEVEL_NOTE);
        }
        let picked = crate::mesh_stack::each_once(picked);
        Ok(Some((picked, element.count(&mesh) as u32)))
    }
}
