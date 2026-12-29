//! Selections in the Mesh Stack list (BEHAVIOR-MESHOP-SELECTIONS MSS-02,
//! MSS-03, MSS-20, MSS-21; core in meshop_selection_items.rs), laid out
//! like the op's Falloffs (mesh_stack_falloff_ui.rs).
//!
//! An op that takes a selection has a **Selection** row under it. Its
//! children are the linked selection rows, top to bottom as they stack (the
//! bottom one is evaluated first, MSS-11, as ops and falloffs are), then a
//! dimmed **(Add Selection)** row that opens the Add browser with New
//! selection types and the scene's Existing selection items (MSS-20).
//! Each row has its own eye (Enable, MSS-10); its Invert and Blend Mode and
//! its item's values are on its own Properties tab, after the op's tab
//! (MSS-03). Rows drag to reorder. A row whose item other ops use too says
//! "shared by N" (MSS-21).
use crate::mesh_stack_ui::OpKey;
use crate::tree_list::{Cell, DropAt, RowIcon, TreeRow};
use crate::unavailable::Gate;
use crate::*;
use operandi_core::kits::kit_selection_op;
use operandi_core::mesh_stack_editor::{IndexEdit, OpRef, SelOpEdit};
use operandi_core::meshop_selection::{Blend, GROUP_LABEL, SelKind, SelOp};
use operandi_core::meshop_selection_items::SelLink;
use operandi_core::meshop_types::SelElement;

/// The Mesh Stack list's state for its ops' input rows.
#[derive(Default)]
pub(crate) struct StackInputs {
    /// Op rows whose arrow was clicked, as (item, op), and whether that
    /// opened them. The others are open when the op has a selection or a
    /// falloff. Kept as a state, not as "the other way round": else
    /// adding a step's first falloff would fold the row it's added in.
    pub(crate) op_open: std::collections::HashMap<(u64, u64), bool>,
    /// Selection, Effector and Falloffs group rows folded away. Open by
    /// default.
    pub(crate) closed_slots: std::collections::HashSet<crate::mesh_stack_ui::OpKey>,
    /// The op the Add Selection browser adds to (MSS-20).
    pub(crate) add_selection_target: Option<OpRef>,
    /// The selection row picked in the list, as (op, row; bottom = 0),
    /// whose tab Properties shows (MSS-03).
    pub(crate) selection: Option<(OpRef, usize)>,
    /// Meshes whose Stack Helpers row is open in the Items list (MSS-51;
    /// mesh_stack_helpers_ui.rs).
    pub(crate) open_helpers: std::collections::HashSet<u64>,
    /// Selection groups whose rows are folded away in the list (MSS-82;
    /// mesh_stack_selection_groups_ui.rs). Open by default.
    pub(crate) closed_groups: std::collections::HashSet<u64>,
    /// The row picked inside a group, as (group item, row; bottom = 0),
    /// shown on the tab of the op's row that holds the group.
    pub(crate) group_row: Option<(u64, usize)>,
    /// The group the Add Selection browser adds to, instead of the op.
    pub(crate) add_in_group: Option<u64>,
    /// Falloff groups folded away in the list (MSS-82;
    /// mesh_stack_falloff_groups_ui.rs). Open by default.
    pub(crate) closed_falloff_groups: std::collections::HashSet<u64>,
    /// The falloff row picked inside a falloff group, as (group, falloff).
    pub(crate) falloff_group_row: Option<(u64, u64)>,
    /// The falloff group the Add Falloff browser adds to, instead of the op.
    pub(crate) add_falloff_in_group: Option<u64>,
    /// Selection or falloff rows picked together with Ctrl / Shift, all in
    /// one list (mesh_stack_group_rows_ui.rs).
    pub(crate) rows_picked: Vec<crate::mesh_stack_ui::OpKey>,
    /// The last list row clicked: where a Shift+click range starts.
    pub(crate) rows_anchor: Option<crate::mesh_stack_ui::OpKey>,
    /// Meshes whose own top row is folded, hiding their operators
    /// (MOL-01). Open by default.
    pub(crate) closed_meshes: std::collections::HashSet<u64>,
}

/// The Add browser for an op's Selection input.
pub(crate) const ADD_SELECTION: &str = "add-selection";
/// What the Add browser's ids of the kits' rules start with; the rule's id
/// follows, since two kits may use one label.
const KIT_ENTRY: &str = "kit:";
/// The Selection slot row's name (MSS-02).
pub(crate) const SELECTION_SLOT: &str = "Selection";
/// The row that opens the Add browser.
pub(crate) const ADD_SELECTION_ROW: &str = "(Add Selection)";
/// Why a row's Invert and Blend Mode are greyed while it's off (UIC-92).
const ROW_OFF: &str = "Turn Enable on to use this selection row";
/// MSS-97: why Select by Index's buttons are greyed.
const INDEX_ROW_NOT_PICKED: &str =
    "Pick this row in the Mesh Stack list (Ctrl+click its operation to keep that picked too)";
const NOTHING_SELECTED: &str =
    "Select elements in the viewport first, with this row picked (on the operation's input)";

/// The Add browser's contents (MSS-20): a New entry per selection type and
/// the scene's selection items under Existing. Ids are `new:<label>` and
/// `existing:<item id>`. Every type fits every op: a rule picks in its own
/// kind and hands it over in the op's (MSS-04).
pub(crate) fn selection_catalog(scene: &operandi_core::Scene) -> crate::add_browser::Catalog {
    let icon = Some(crate::icons::Icon::TagSelectionSet);
    let mut entries: Vec<crate::add_browser::Entry> = SelKind::menu()
        .into_iter()
        .map(|(label, _)| crate::add_browser::Entry {
            id: format!("new:{label}"),
            label: label.into(),
            folder: vec!["New".into()],
            icon,
        })
        .collect();
    // MSS-80: a group, after the selection types.
    entries.push(crate::add_browser::Entry {
        id: format!("new:{GROUP_LABEL}"),
        label: GROUP_LABEL.into(),
        folder: vec!["New".into()],
        icon: Some(crate::icons::Icon::TreeGroup),
    });
    // The kits' rules, in a folder per kit.
    entries.extend(
        kit_selection_op::on()
            .iter()
            .map(|rule| crate::add_browser::Entry {
                id: format!("{KIT_ENTRY}{}", rule.id()),
                label: rule.decl().label.clone(),
                folder: vec!["New".into(), rule.kit_name().into()],
                icon,
            }),
    );
    entries.extend(
        scene
            .selection_items
            .items
            .iter()
            .map(|i| crate::add_browser::Entry {
                id: format!("existing:{}", i.id),
                label: i.name.clone(),
                folder: vec!["Existing".into()],
                icon,
            }),
    );
    crate::add_browser::Catalog {
        roots: vec!["New".into(), "Existing".into()],
        entries,
        plain: false,
    }
}

/// The edit an Add browser pick makes.
pub(crate) fn picked_selection(id: &str) -> Option<SelOpEdit> {
    if id.strip_prefix("new:") == Some(GROUP_LABEL) {
        return Some(SelOpEdit::Add(SelOp::new(SelKind::Group {
            rows: Vec::new(),
            resolved: Vec::new(),
        })));
    }
    if let Some(id) = id.strip_prefix(KIT_ENTRY) {
        let rules = kit_selection_op::on();
        let rule = rules.iter().find(|rule| rule.id() == id)?;
        return Some(SelOpEdit::Add(SelOp::new(rule.kind())));
    }
    if let Some(label) = id.strip_prefix("new:") {
        let (_, kind) = SelKind::menu().into_iter().find(|(l, _)| *l == label)?;
        return Some(SelOpEdit::Add(SelOp::new(kind)));
    }
    Some(SelOpEdit::Link(id.strip_prefix("existing:")?.parse().ok()?))
}

/// A row's tooltip summary: "Add", "Subtract, inverted", "Off: skipped".
pub(crate) fn selection_space_row(ui: &mut egui::Ui, op: &mut SelOp) {
    use operandi_core::meshop_selection::SelectionSpace::{Model, World};
    if op.kind.measures_geometry() {
        // UIC-113: match the existing Properties choice rows.
        let mut options = vec![(Some(Model), "Model"), (Some(World), "World")];
        if op.space.is_none() {
            options.push((None, "World (Legacy)"));
        }
        crate::form::rows::choice_d(
            ui,
            "Space",
            &mut op.space,
            &Some(Model),
            &options,
            "Model follows the mesh's own coordinates. World measures the transformed mesh. World (Legacy) preserves older picks.",
        );
    }
}

fn row_summary(link: &SelLink) -> String {
    if !link.enable {
        return "Off: skipped".into();
    }
    let mut out = link.blend.label().to_owned();
    if link.invert {
        out.push_str(", inverted");
    }
    if let Some(from) = link.convert {
        out.push_str(&format!(", from {}", from.plural()));
    }
    if link.tight {
        out.push_str(", tight");
    }
    out
}

/// `op`'s rows as (tab name, row), bottom first. A tab is named after its
/// selection item; an item linked twice gets "(2)" on its second tab.
pub(crate) fn tab_names(
    scene: &operandi_core::Scene,
    op: &operandi_core::mesh_stack::MeshOp,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for link in &op.selection {
        let base = scene
            .selection_items
            .get(link.item)
            .map_or_else(|| "(missing selection)".to_owned(), |i| i.name.clone());
        let mut name = base.clone();
        let mut n = 2;
        while out.contains(&name) {
            name = format!("{base} ({n})");
            n += 1;
        }
        out.push(name);
    }
    out
}

impl Operandi {
    /// The op `r` of the scene, when it exists.
    pub(crate) fn stack_op(&self, r: OpRef) -> Option<&operandi_core::mesh_stack::MeshOp> {
        let s = self.editor.scene.item(r.item)?.mesh_stack.as_ref()?;
        s.ops.get(s.index_of(r.op)?)
    }

    /// The selection row picked on its own (MSS-94), on the active mesh,
    /// with no op row picked.
    pub(crate) fn picked_row_alone(&self) -> Option<(OpRef, usize)> {
        let active = self.editor.scene.active()?.id;
        self.editor
            .picked_sel_row()
            .filter(|(r, _)| r.item == active && self.editor.meshop_row.is_none())
    }

    /// Selection row `n` of `op`'s tab name.
    pub(crate) fn row_tab_name(&self, op: OpRef, n: usize) -> Option<String> {
        tab_names(&self.editor.scene, self.stack_op(op)?)
            .into_iter()
            .nth(n)
    }

    /// The selected op's selection tabs (MSS-03), as (tab name, row).
    pub(crate) fn op_selection_tabs(&self) -> Vec<(String, usize)> {
        let Some((item, op)) = self.selected_mesh_op() else {
            return Vec::new();
        };
        let Some(op) = self.stack_op(OpRef { item: item.id, op }) else {
            return Vec::new();
        };
        tab_names(&self.editor.scene, op)
            .into_iter()
            .enumerate()
            .map(|(n, name)| (name, n))
            .collect()
    }

    /// Adds the Selection rows under op `op` of mesh `item` (MSS-02).
    pub(crate) fn selection_slot_rows(
        &self,
        item: u64,
        op: &operandi_core::mesh_stack::MeshOp,
        rows: &mut Vec<TreeRow<OpKey>>,
    ) {
        let mut slot = TreeRow::new(OpKey::SelSlot(item, op.id), 1, SELECTION_SLOT, 2);
        slot.fixed = true;
        slot.disclosure = self.slot_open(slot.key, !op.selection.is_empty());
        slot.tip = Some(
            "The selections this operation works on, stacked: the bottom one starts from \
             nothing and each one above blends in. None (or all off) = the whole mesh. Drag a \
             selection to reorder"
                .into(),
        );
        rows.push(slot);
        if rows.last().is_some_and(|r| r.disclosure == Some(false)) {
            return;
        }
        let scene = &self.editor.scene;
        let names = tab_names(scene, op);
        let r = OpRef { item, op: op.id };
        let picked_row = self.editor.picked_sel_row();
        // Top to bottom as they stack: the last row is evaluated first.
        for (n, link) in op.selection.iter().enumerate().rev() {
            let key = OpKey::Sel(item, op.id, n);
            let picked = picked_row == Some((r, n));
            let nested = self.mesh_stack_toggled.group_row.filter(|_| picked);
            let mut row = self.link_row(key, 2, names[n].clone(), link, picked && nested.is_none());
            // UIC-141: keep the containing group highlighted with its child.
            row.ancestor_highlight = nested.is_some();
            rows.push(row);
            self.group_rows(r, link.item, 3, nested, rows);
        }
        let mut add = TreeRow::new(OpKey::AddSel(item, op.id), 2, ADD_SELECTION_ROW, 2);
        add.style.dimmed = true;
        add.fixed = true;
        add.tip =
            Some("Add a selection on top: a new one, or one already in the scene to share".into());
        rows.push(add);
    }

    /// One selection row of the list (an op's or a group's), as `key` at
    /// `depth`: its eye is the row's Enable (MSS-10, UIC-01), and a shared
    /// item says so (MSS-21). A group's row has a disclosure arrow.
    pub(crate) fn link_row(
        &self,
        key: OpKey,
        depth: usize,
        name: String,
        link: &SelLink,
        picked: bool,
    ) -> TreeRow<OpKey> {
        let scene = &self.editor.scene;
        let users = scene.selection_item_users(link.item).len();
        let group = scene
            .selection_items
            .get(link.item)
            .is_some_and(|i| matches!(i.kind, SelKind::Group { .. }));
        let rename_text = scene
            .selection_items
            .get(link.item)
            .map(|item| item.name.clone());
        let name = if users > 1 {
            format!("{name} · shared by {users}")
        } else {
            name
        };
        let mut row = TreeRow::new(key, depth, name, 2);
        row.rename_text = rename_text;
        row.icon = RowIcon::Icon(if group {
            crate::icons::Icon::TreeGroup
        } else {
            crate::icons::Icon::TagSelectionSet
        });
        row.disclosure = group.then(|| !self.mesh_stack_toggled.closed_groups.contains(&link.item));
        row.fixed = true;
        row.renamable = row.rename_text.is_some();
        row.double_click_renames = true;
        row.draggable = true;
        row.cells[0] = Cell::Toggle {
            on: link.enable,
            tip: "On or off · off skips this selection".into(),
            dimmed: false,
        };
        row.style.dimmed = !link.enable;
        row.selected = if picked {
            tree_list::Selected::Primary
        } else {
            tree_list::Selected::No
        };
        let summary = row_summary(link);
        row.tip = Some(if users > 1 {
            format!("{summary} · Shared: {users} operations use this selection")
        } else {
            format!("{summary} · Its settings are on its own tab in Properties")
        });
        row
    }

    /// Whether an op row shows its inputs (Selection and Falloffs): open
    /// when it has a selection or a falloff, closed otherwise (so a long
    /// stack stays short), until its disclosure arrow is clicked. `None`
    /// for ops with neither input.
    pub(crate) fn op_inputs_open(
        &self,
        item: u64,
        op: &operandi_core::mesh_stack::MeshOp,
    ) -> Option<bool> {
        let falloff = operandi_core::meshop_tool_chain::takes_falloff(op.kind.type_id());
        let selection = op.kind.takes_selection();
        (falloff || selection).then(|| {
            let filled = !op.falloffs.is_empty() || !op.selection.is_empty();
            let clicked = self.mesh_stack_toggled.op_open.get(&(item, op.id));
            clicked.copied().unwrap_or(filled)
        })
    }

    /// Group row `key`'s arrow (UIC-35): none while it holds nothing
    /// (MOL-04), else whether it's open.
    pub(crate) fn slot_open(&self, key: OpKey, filled: bool) -> Option<bool> {
        filled.then(|| !self.mesh_stack_toggled.closed_slots.contains(&key))
    }

    /// Opens the Add Selection browser for `op` at `rect`.
    pub(crate) fn open_add_selection(&mut self, op: OpRef, rect: egui::Rect) {
        self.mesh_stack_toggled.add_selection_target = Some(op);
        self.mesh_stack_toggled.add_in_group = None;
        let entry = self
            .add_browsers
            .entry(ADD_SELECTION)
            .or_insert_with(|| (Default::default(), egui::Rect::NOTHING));
        entry.0.open = true;
        entry.1 = rect;
    }

    /// The Add Selection browser while it's open; runs what was picked and
    /// brings the new top row's tab up.
    pub(crate) fn add_selection_browser(&mut self, ctx: &egui::Context) {
        let catalog = selection_catalog(&self.editor.scene);
        if let Some(id) = self.show_add_browser(ctx, ADD_SELECTION, "Add Selection", catalog)
            && let Some(op) = self.mesh_stack_toggled.add_selection_target
            && let Some(edit) = picked_selection(&id)
        {
            if let Some(group) = self.mesh_stack_toggled.add_in_group {
                self.add_to_group(op, group, edit);
                return;
            }
            // MSS-94: the new row is picked, with its op when that was.
            let with_op = self.editor.meshop_row
                == Some(operandi_core::mesh_stack_editor::OpRow {
                    item: op.item,
                    op: Some(op.op),
                });
            self.run(Command::MeshOpSelOp { op, edit });
            if let Some(n) = self
                .stack_op(op)
                .and_then(|o| o.selection.len().checked_sub(1))
            {
                self.pick_op_selection_with(op, n, with_op);
            }
        }
    }

    /// Picks op `op`'s selection row `n` on its own (MSS-94), its tab in
    /// front.
    pub(crate) fn pick_op_selection(&mut self, op: OpRef, n: usize) {
        self.pick_op_selection_with(op, n, false);
    }

    /// Picks op `op`'s selection row `n`, with the op too when `with_op`
    /// (MSS-94/95), its tab in front.
    pub(crate) fn pick_op_selection_with(&mut self, op: OpRef, n: usize, with_op: bool) {
        if let Err(e) = self.editor.meshop_select_row(Some((op, n)), with_op) {
            self.status = e;
            return;
        }
        self.mesh_stack_toggled.selection = Some((op, n));
        self.mesh_stack_toggled.group_row = None;
        self.mesh_stack_falloff = None;
        if let Some(name) = self.row_tab_name(op, n) {
            self.properties_tab = name;
        }
    }

    /// A selection row's eye: flips its Enable.
    pub(crate) fn toggle_selection_row(&mut self, op: OpRef, n: usize) {
        let items = &self.editor.scene.selection_items;
        let Some(mut s) = self
            .stack_op(op)
            .and_then(|o| o.selection.get(n))
            .and_then(|l| l.view(items))
        else {
            return;
        };
        s.enable = !s.enable;
        self.run(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::Set(n, s),
        });
    }

    /// Takes selection row `n` out of `op` (the item stays, MSS-22).
    pub(crate) fn remove_selection_row(&mut self, op: OpRef, n: usize) {
        self.run(Command::MeshOpSelOp {
            op,
            edit: SelOpEdit::Remove(n),
        });
        if self
            .mesh_stack_toggled
            .selection
            .is_some_and(|(o, _)| o == op)
        {
            self.mesh_stack_toggled.selection = None;
        }
    }

    /// A selection row dropped among its own op's rows: reorders them.
    /// Rows show top = last evaluated; selection rows are fixed, so a drop
    /// on one lands below it, and one on the Selection row goes to the top.
    pub(crate) fn drop_selection_row(&mut self, keys: &[OpKey], at: DropAt<OpKey>) {
        let [OpKey::Sel(item, op, from)] = *keys else {
            return;
        };
        let r = OpRef { item, op };
        let Some(count) = self.stack_op(r).map(|o| o.selection.len()) else {
            return;
        };
        let mine = |i: u64, o: u64| (i, o) == (item, op);
        let target = match at {
            DropAt::After(OpKey::SelSlot(i, o)) | DropAt::On(OpKey::SelSlot(i, o))
                if mine(i, o) =>
            {
                Some(count)
            }
            DropAt::Before(OpKey::Sel(i, o, m)) | DropAt::On(OpKey::Sel(i, o, m)) if mine(i, o) => {
                Some(m + 1)
            }
            DropAt::After(OpKey::Sel(i, o, m)) if mine(i, o) => Some(m),
            _ => None,
        };
        let Some(mut to) = target else {
            return;
        };
        if to > from {
            to -= 1;
        }
        if to == from {
            return;
        }
        self.run(Command::MeshOpSelOp {
            op: r,
            edit: SelOpEdit::Move(from, to),
        });
        if self.mesh_stack_toggled.selection == Some((r, from)) {
            self.mesh_stack_toggled.selection = Some((r, to));
        }
    }

    /// The op tab's list of its selection rows (MSS-03): one button per
    /// row, top to bottom as in the list, that brings its tab up, and Add
    /// Selection. Returns the row picked and where Add Selection was
    /// clicked.
    pub(crate) fn op_selection_list(
        &self,
        ui: &mut egui::Ui,
        op: &operandi_core::mesh_stack::MeshOp,
    ) -> (Option<usize>, Option<egui::Rect>) {
        use crate::form::rows;
        let names = tab_names(&self.editor.scene, op);
        let mut picked = None;
        for (n, link) in op.selection.iter().enumerate().rev() {
            let label = format!("{} ({})", names[n], row_summary(link));
            if rows::button(ui, &label)
                .on_hover_text("Show this selection's settings on its own tab")
                .clicked()
            {
                picked = Some(n);
            }
        }
        let b = rows::button(ui, "Add Selection…").on_hover_text(
            "Add a selection on top: a new one, or one already in the scene to share",
        );
        (picked, b.clicked().then_some(b.rect))
    }

    /// Selection row `n` of `op`'s tab (MSS-03): the row's own Enable,
    /// Invert and Blend Mode (MSS-10, MSS-14), then its selection item's
    /// values, shared by every op that links it (MSS-21).
    pub(crate) fn selection_row_tab(&mut self, ui: &mut egui::Ui, op: OpRef, n: usize) {
        use crate::form::rows;
        let scene = &self.editor.scene;
        let Some(stack) = scene.item(op.item).and_then(|i| i.mesh_stack.as_ref()) else {
            return;
        };
        let Some(index) = stack.index_of(op.op) else {
            return;
        };
        let the_op = &stack.ops[index];
        let Some(link) = the_op.selection.get(n) else {
            rows::note(ui, "This selection row is gone.");
            return;
        };
        let Some(current) = link.view(&scene.selection_items) else {
            rows::note(ui, "This row's selection item is gone.");
            if rows::button(ui, "Remove Selection").clicked() {
                self.remove_selection_row(op, n);
            }
            return;
        };
        let what = the_op
            .kind
            .def()
            .map_or("polygons", |d| d.selection_element().plural());
        let below = stack.ops[..index].to_vec();
        let users = scene.selection_item_users(link.item).len();
        let name = scene
            .selection_items
            .get(link.item)
            .map_or_else(String::new, |i| i.name.clone());
        let active = self.editor.primitive_weights();
        let mut next = current.clone();
        let mut remove = false;
        // MSS-96/97: Select by Index's buttons, live while this row is
        // picked; all but Clear need a selection at its level.
        let row_picked = self.editor.picked_sel_row() == Some((op, n));
        let has_selection = self.editor.stack_selection().is_some_and(|s| !s.is_empty());
        let mut index_edit = None;
        rows::scope(ui, "mesh-op-selection-row", |ui| {
            rows::section(ui, "Selection Row", false, |ui| {
                row_settings(ui, &mut next);
                selection_space_row(ui, &mut next);
                remove = rows::button(ui, "Remove Selection")
                    .on_hover_text("Unlink this selection; nothing else changes")
                    .clicked();
            });
            rows::section(ui, "Selection", false, |ui| {
                rows::value(ui, "Selection", &name);
                rows::value(ui, "Type", current.kind.label());
                crate::mesh_stack_ui::selop_kind_rows(
                    ui,
                    &mut next.kind,
                    what,
                    &below,
                    active.as_ref(),
                );
                if matches!(current.kind, SelKind::Index { .. }) {
                    index_edit = index_buttons(ui, what, row_picked, has_selection);
                }
                rows::value(
                    ui,
                    "Used By",
                    &match users {
                        0 | 1 => "This operation".to_owned(),
                        n => format!("{n} operations: a change here changes them all"),
                    },
                );
            });
        });
        let top = link.item;
        if let Some(edit) = index_edit {
            self.run(Command::MeshOpIndex { op, edit });
            return;
        }
        if remove {
            self.remove_selection_row(op, n);
            return;
        } else if next != current && !self.run_space_change(op, None, n, &current, &next) {
            self.run_folded(ui, op, SelOpEdit::Set(n, next));
        }
        // MSS-82: a row picked inside this row's group.
        self.group_row_section(ui, op, top);
    }

    /// UIC-160: a Space dropdown edit takes the same route as a typed command.
    pub(crate) fn run_space_change(
        &mut self,
        op: OpRef,
        group: Option<u64>,
        n: usize,
        current: &SelOp,
        next: &SelOp,
    ) -> bool {
        use operandi_core::meshop_selection::SelectionSpace::{Model, World};
        let space = match next.space {
            Some(Model) => "model",
            Some(World) => "world",
            None => return false,
        };
        let mut only_space = current.clone();
        only_space.space = next.space;
        if current.space == next.space || only_space != *next {
            return false;
        }
        let group = group.map_or_else(String::new, |id| format!(" group:{id}"));
        self.execute(&format!(
            "selop.edit item:{} index:{n} space:{space}{group}",
            op.text()
        ));
        true
    }

    /// Runs a selection edit from a Properties field: one undo step per
    /// drag (SAFE-13), as the op's own fields.
    pub(crate) fn run_folded(&mut self, ui: &egui::Ui, op: OpRef, edit: SelOpEdit) {
        let dragging = ui.input(|i| i.pointer.any_down());
        let gesture = match self.mesh_stack_gesture {
            Some(g) if dragging => g,
            _ => crate::colour_field::next_gesture(),
        };
        self.mesh_stack_gesture = dragging.then_some(gesture);
        let previous = self.editor.history.undo_fold.replace(gesture);
        self.run(Command::MeshOpSelOp { op, edit });
        self.editor.history.undo_fold = previous;
    }
}

/// Select by Index's buttons, in MSS-96's order: Set, Clear, Add,
/// Remove. Greyed with their reason (UIC-92) unless the row is picked;
/// Set, Add and Remove also need elements selected (MSS-97). Clicking
/// in the viewport never changes the row by itself (MSS-99).
fn index_buttons(
    ui: &mut egui::Ui,
    what: &str,
    row_picked: bool,
    has_selection: bool,
) -> Option<IndexEdit> {
    use crate::form::rows;
    let not_picked = crate::unavailable::unless(row_picked, INDEX_ROW_NOT_PICKED);
    let empty = crate::unavailable::first([
        not_picked,
        crate::unavailable::unless(has_selection, NOTHING_SELECTED),
    ]);
    let set_tip = format!("Use the {what} selected in the viewport");
    let add_tip = format!("Add the {what} selected in the viewport");
    let remove_tip = format!("Take the selected {what} out");
    let buttons = [
        ("Set", IndexEdit::Set, empty, set_tip.as_str()),
        (
            "Clear",
            IndexEdit::Clear,
            not_picked,
            "Empty it: the whole mesh",
        ),
        ("Add", IndexEdit::Add, empty, add_tip.as_str()),
        ("Remove", IndexEdit::Remove, empty, remove_tip.as_str()),
    ];
    let mut out = None;
    for (label, edit, gate, tip) in buttons {
        ui.gated_ui(gate, |ui| {
            if rows::button(ui, label).on_hover_text(tip).clicked() {
                out = Some(edit);
            }
        });
    }
    out
}

/// A selection row's own settings (MSS-10, MSS-14): Enable, then Invert
/// and Blend Mode, greyed in place with their reason while it's off
/// (UIC-92/117).
pub(crate) fn row_settings(ui: &mut egui::Ui, s: &mut SelOp) {
    use crate::form::rows;
    rows::check_d(
        ui,
        "Enable",
        &mut s.enable,
        true,
        "Use this selection in this operation; off skips it (the eye in the list)",
    );
    let off = crate::unavailable::unless(s.enable, ROW_OFF);
    let default_blend = s.kind.default_blend();
    ui.gated_ui(off, |ui| {
        rows::check_d(
            ui,
            "Invert",
            &mut s.invert,
            false,
            "Pick what it doesn't, in this operation only",
        );
        let blends: Vec<(Blend, &str)> = Blend::ALL.iter().map(|b| (*b, b.label())).collect();
        rows::choice_d(
            ui,
            "Blend Mode",
            &mut s.blend,
            &default_blend,
            &blends,
            "How it combines with the selections below it: Override uses only this one, Add \
             joins, Subtract takes out, Multiply keeps the overlap",
        );
        // MSS-70: picks in another kind, handed over in the op's.
        let kinds = [
            (None, "(none)"),
            (Some(SelElement::Polygon), "Polygons"),
            (Some(SelElement::Edge), "Edges"),
            (Some(SelElement::Point), "Points"),
        ];
        rows::choice_d(
            ui,
            "Convert From",
            &mut s.convert,
            &None,
            &kinds,
            "Pick in another kind, then convert to this operation's (MSS-110): going down, \
             every edge or point of a picked polygon and both ends of a picked edge count; \
             going up, only edges and polygons whose points or edges are all picked",
        );
        // GitHub #502 (MSS-111, Operandi's own, Jason 2026-12-05).
        rows::check_d(
            ui,
            "Tight Conversion",
            &mut s.tight,
            false,
            "When this row's polygons become edges or points, keep only what is inside them: \
             edges two picked polygons share and points with such edges all round, not the \
             outline",
        );
    });
}
