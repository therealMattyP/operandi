//! Selection items and links (BEHAVIOR-MESHOP-SELECTIONS MSS-01..22).
//!
//! A selection op (Select by Index, Select by Polygon Tag, Select Loop,
//! ...) is an item of the scene of its own (MSS-01), kept in
//! [`Scene::selection_items`]: not a child of a mesh or an op, and not in
//! the Items list (MSS-50). An op takes a selection through its Selection
//! input, an ordered list of links ([`MeshOp::selection`], bottom first,
//! MSS-02). A link names a selection item and carries the row's own
//! Enable, Invert and Blend Mode (MSS-10, MSS-14), so one shared item can
//! Add on one op and Subtract on another (MSS-21).
//!
//! Lifetimes (MSS-22): removing a row removes only its link; an item that
//! loses its last user because its op or mesh was deleted (or frozen
//! away) is deleted with it ([`settle`], run with every recorded edit).
//! A mesh that is copied (Duplicate, paste, Unmerge) gets its own copies
//! of the selection items it shared with its source, so editing the copy's
//! selection never changes the original (Operandi's own).
//!
//! Old scenes (native version 74 and older) kept each op's Select by Index
//! and selection ops inside the op. Reading one makes a link per row that
//! carries its kind ([`SelLink::legacy`]); [`adopt_legacy`] then turns
//! each into an item, in the same order and with the same settings.
use crate::Scene;
use crate::mesh_stack::MeshOp;
use crate::meshop_selection::{Blend, SelKind, SelOp};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// One selection item (MSS-01): a name and what it picks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionItem {
    pub id: u64,
    pub name: String,
    /// Not flattened: several kinds have a `name` value of their own.
    pub kind: SelKind,
}

/// The scene's selection items. Ids count from 1 in their own range,
/// separate from scene item ids, and are never reused within a scene.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelectionItems {
    pub items: Vec<SelectionItem>,
    pub next_id: u64,
}
impl Default for SelectionItems {
    fn default() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
        }
    }
}
impl SelectionItems {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
    pub fn get(&self, id: u64) -> Option<&SelectionItem> {
        self.items.iter().find(|i| i.id == id)
    }
    pub fn get_mut(&mut self, id: u64) -> Option<&mut SelectionItem> {
        self.items.iter_mut().find(|i| i.id == id)
    }
    /// A new item of `kind`, named after it ("Select by Index",
    /// "Select by Index 2", ...). Returns its id.
    pub fn add(&mut self, kind: SelKind) -> u64 {
        let id = self.next_id;
        self.next_id += 1;
        let base = kind.label();
        let taken: BTreeSet<&str> = self.items.iter().map(|i| i.name.as_str()).collect();
        let name = (1..)
            .map(|n| {
                if n == 1 {
                    base.to_string()
                } else {
                    format!("{base} {n}")
                }
            })
            .find(|n| !taken.contains(n.as_str()))
            .expect("some name is free");
        self.items.push(SelectionItem { id, name, kind });
        id
    }
    /// Checks items read from a file or script: unique ids below `next_id`.
    pub fn validate(&self) -> crate::Result<()> {
        let mut seen = BTreeSet::new();
        for i in &self.items {
            if i.id == 0 || i.id >= self.next_id || !seen.insert(i.id) {
                return Err("The scene's selection items have repeated or out-of-range ids".into());
            }
        }
        Ok(())
    }
}

/// How deep groups are read (MSS-81); deeper rows are left out.
pub const MAX_GROUP_DEPTH: usize = 16;

impl SelectionItems {
    /// `id` and every item inside it when it is a group, at any depth
    /// (MSS-81), added to `out`.
    pub fn reach(&self, id: u64, out: &mut BTreeSet<u64>) {
        if !out.insert(id) {
            return;
        }
        if let Some(SelKind::Group { rows, .. }) = self.get(id).map(|i| &i.kind) {
            for l in rows {
                self.reach(l.item, out);
            }
        }
    }
    /// Whether `group` would hold itself, directly or through another
    /// group, with `rows` as its rows (MSS-81: refused).
    pub fn would_loop(&self, group: u64, rows: &[SelLink]) -> bool {
        let mut seen = BTreeSet::new();
        rows.iter().any(|l| {
            self.reach(l.item, &mut seen);
            seen.contains(&group)
        })
    }
    /// Group `id`'s rows, when it is a group.
    pub fn group_rows_mut(&mut self, id: u64) -> Option<&mut Vec<SelLink>> {
        match &mut self.get_mut(id)?.kind {
            SelKind::Group { rows, .. } => Some(rows),
            _ => None,
        }
    }
}

impl SelKind {
    /// The kind as it is stored: a group without its read rows, a kit's
    /// rule without the kit.
    pub fn stored(mut self) -> Self {
        if let SelKind::Group { resolved, .. } = &mut self {
            resolved.clear();
        }
        if let SelKind::Kit(pick) = &mut self {
            pick.forget();
        }
        self
    }
}

fn yes() -> bool {
    true
}
fn is_true(b: &bool) -> bool {
    *b
}
fn is_false(b: &bool) -> bool {
    !*b
}

/// One row of an op's Selection input (MSS-02, MSS-10, MSS-14): the
/// selection item it names and the row's own settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SelLink {
    pub item: u64,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub enable: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub invert: bool,
    /// Always saved: a new row's default (Add) isn't the old rows' one.
    #[serde(rename = "blendmode")]
    pub blend: Blend,
    /// Convert from (MSS-70), the row's own like its Blend (MSS-14).
    #[serde(
        default,
        rename = "convertfrom",
        skip_serializing_if = "Option::is_none"
    )]
    pub convert: Option<crate::meshop_types::SelElement>,
    /// Tight Conversion (GitHub #502), the row's own like Convert from.
    #[serde(default, rename = "tightconvert", skip_serializing_if = "is_false")]
    pub tight: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub space: Option<crate::meshop_selection::SelectionSpace>,
    /// A row read from an old scene: its kind, until [`adopt_legacy`]
    /// makes it an item (`item` is 0 meanwhile). Never saved.
    #[serde(skip)]
    pub legacy: Option<Box<SelKind>>,
}
impl SelLink {
    /// A new row with the default settings (MSS-10 v1.1: on, not
    /// inverted, Add; the bottom row starts from empty, so Add there is
    /// the same as Override).
    pub fn new(item: u64) -> Self {
        Self {
            item,
            enable: true,
            invert: false,
            blend: Blend::Add,
            convert: None,
            tight: false,
            space: None,
            legacy: None,
        }
    }
    /// A row carrying `s`'s settings, naming `item`.
    pub fn with_settings(item: u64, s: &SelOp) -> Self {
        Self {
            item,
            enable: s.enable,
            invert: s.invert,
            blend: s.blend,
            convert: s.convert,
            tight: s.tight,
            space: s.space,
            legacy: None,
        }
    }
    /// A row carrying its own kind and `s`'s settings, not an item yet:
    /// how an old scene's rows are read. It evaluates as it is and becomes
    /// an item with the next recorded edit or when the scene is read
    /// ([`adopt_legacy`]).
    pub fn inline(s: SelOp) -> Self {
        Self {
            legacy: Some(Box::new(s.kind.clone())),
            ..Self::with_settings(0, &s)
        }
    }
    /// The row as one selection op: the item's kind (or the legacy kind)
    /// with this row's settings. `None` when the item is gone.
    pub fn view(&self, items: &SelectionItems) -> Option<SelOp> {
        self.view_at(items, 0)
    }
    /// [`view`](Self::view) `depth` groups down: a group's rows are read
    /// too (MSS-80), at most [`MAX_GROUP_DEPTH`] deep, which also stops a
    /// group that holds itself in a damaged file.
    fn view_at(&self, items: &SelectionItems, depth: usize) -> Option<SelOp> {
        let mut kind = match &self.legacy {
            Some(k) => (**k).clone(),
            None => items.get(self.item)?.kind.clone(),
        };
        if let SelKind::Group { rows, resolved } = &mut kind
            && depth < MAX_GROUP_DEPTH
        {
            *resolved = rows
                .iter()
                .filter_map(|l| l.view_at(items, depth + 1))
                .collect();
        }
        if let SelKind::Kit(pick) = &mut kind {
            pick.find();
        }
        Some(SelOp {
            enable: self.enable,
            invert: self.invert,
            blend: self.blend,
            convert: self.convert,
            tight: self.tight,
            space: self.space,
            kind,
        })
    }
}

impl MeshOp {
    /// Its selection rows as selection ops, bottom first (MSS-11); `None`
    /// for a row whose item is gone.
    pub fn selection_rows(&self, items: &SelectionItems) -> Vec<Option<SelOp>> {
        self.selection.iter().map(|l| l.view(items)).collect()
    }
    /// Whether its result depends on the scene time: its own, or that of a
    /// kit's rule on its Selection.
    pub fn uses_time(&self, items: &SelectionItems) -> bool {
        self.kind.uses_time()
            || !self.selection.is_empty()
                && crate::meshop_selection::uses_time(&self.selection_rows(items))
    }
    /// The numbers of its bottom-most Select by Index row (the one the
    /// Set / Add / Remove / Clear buttons edit, MSS-43); `None` without one.
    pub fn index_numbers(&self, items: &SelectionItems) -> Option<Vec<u32>> {
        self.selection_rows(items)
            .into_iter()
            .flatten()
            .find_map(|r| match r.kind {
                SelKind::Index { index, .. } => Some(
                    crate::mesh_stack::SelectByIndex::parse(&index)
                        .unwrap_or_default()
                        .polygons,
                ),
                _ => None,
            })
    }
}

impl Scene {
    /// The ops (as mesh item, op) whose Selection input links selection
    /// item `id`; more than one means it is shared (MSS-21).
    pub fn selection_item_users(&self, id: u64) -> Vec<crate::mesh_stack_editor::OpRef> {
        self.items
            .iter()
            .flat_map(|i| {
                i.mesh_stack
                    .iter()
                    .flat_map(|s| &s.ops)
                    .filter(|op| op.selection.iter().any(|l| l.item == id))
                    .map(move |op| crate::mesh_stack_editor::OpRef {
                        item: i.id,
                        op: op.id,
                    })
            })
            .collect()
    }
}

/// Every link in `scene`, with the mesh item it is on.
fn links_mut(scene: &mut Scene) -> impl Iterator<Item = (u64, &mut SelLink)> {
    scene.items.iter_mut().flat_map(|i| {
        let id = i.id;
        i.mesh_stack
            .iter_mut()
            .flat_map(|s| &mut s.ops)
            .flat_map(|op| &mut op.selection)
            .map(move |l| (id, l))
    })
}

/// How many links name each selection item, by mesh item.
fn users(scene: &Scene) -> BTreeMap<u64, BTreeSet<u64>> {
    let mut out: BTreeMap<u64, BTreeSet<u64>> = BTreeMap::new();
    for i in &scene.items {
        for op in i.mesh_stack.iter().flat_map(|s| &s.ops) {
            for l in op.selection.iter().filter(|l| l.legacy.is_none()) {
                // Items inside a linked group are in use too (MSS-81).
                let mut reached = BTreeSet::new();
                scene.selection_items.reach(l.item, &mut reached);
                for id in reached {
                    out.entry(id).or_default().insert(i.id);
                }
            }
        }
    }
    out
}

/// Turns every row read from an old scene into a selection item (in the
/// same order, with the same settings), so each op's private selection
/// becomes its own items.
pub fn adopt_legacy(scene: &mut Scene) {
    // Looked for by reading: borrowing every item mutably after every
    // command gives the item list a new stamp and, when a scene copy
    // shares it, a copy of its own (stamped_items.rs).
    let any_legacy = scene.items.iter().any(|i| {
        (i.mesh_stack.iter().flat_map(|s| &s.ops))
            .any(|op| op.selection.iter().any(|l| l.legacy.is_some()))
    });
    if !any_legacy {
        return;
    }
    let mut kinds = Vec::new();
    for (_, l) in links_mut(scene) {
        if let Some(k) = l.legacy.take() {
            kinds.push(*k);
        }
    }
    if kinds.is_empty() {
        return;
    }
    let ids: Vec<u64> = kinds
        .into_iter()
        .map(|k| scene.selection_items.add(k))
        .collect();
    let mut ids = ids.into_iter();
    for (_, l) in links_mut(scene) {
        if l.item == 0 {
            l.item = ids.next().expect("one id per legacy row");
        }
    }
}

/// Run with every recorded edit (`Editor::record`), `before` being the
/// scene before it (MSS-22):
/// - rows read from old data become items ([`adopt_legacy`]);
/// - a mesh item that wasn't in `before` gets its own copies of the
///   selection items it shares with other meshes (a copy's selection is
///   its own);
/// - an item that was in use before and has no user now, because the op or
///   mesh that used it is gone, is deleted. Removing a row alone keeps the
///   item (MSS-22), so it can still be linked again.
pub fn settle(scene: &mut Scene, before: &Scene) {
    adopt_legacy(scene);
    // Copies first, so a copy's items are never counted as shared.
    let now = users(scene);
    let old_items: BTreeSet<u64> = before.items.iter().map(|i| i.id).collect();
    let mut copies: BTreeMap<(u64, u64), u64> = BTreeMap::new();
    let shared: BTreeSet<u64> = now
        .iter()
        .filter(|(_, meshes)| meshes.len() > 1)
        .map(|(&id, _)| id)
        .collect();
    if !shared.is_empty() {
        let new_meshes: Vec<u64> = scene
            .items
            .iter()
            .map(|i| i.id)
            .filter(|id| !old_items.contains(id))
            .collect();
        for mesh in new_meshes {
            let mut reached = BTreeSet::new();
            for l in scene
                .item(mesh)
                .into_iter()
                .flat_map(|i| i.mesh_stack.iter().flat_map(|s| &s.ops))
                .flat_map(|op| &op.selection)
            {
                scene.selection_items.reach(l.item, &mut reached);
            }
            let wanted: Vec<u64> = reached
                .into_iter()
                .filter(|id| shared.contains(id))
                .collect();
            for id in wanted {
                if copies.contains_key(&(mesh, id)) {
                    continue;
                }
                let Some(kind) = scene.selection_items.get(id).map(|i| i.kind.clone()) else {
                    continue;
                };
                let copy = scene.selection_items.add(kind);
                copies.insert((mesh, id), copy);
            }
        }
        // (Only with copies to hand out: see `adopt_legacy` on borrowing
        // every item mutably.)
        if !copies.is_empty() {
            for (mesh, l) in links_mut(scene) {
                if let Some(&copy) = copies.get(&(mesh, l.item)) {
                    l.item = copy;
                }
            }
        }
        // A copied group's rows name that mesh's copies (MSS-81).
        for (&(mesh, _), &copy) in &copies {
            if let Some(rows) = scene.selection_items.group_rows_mut(copy) {
                for l in rows {
                    if let Some(&c) = copies.get(&(mesh, l.item)) {
                        l.item = c;
                    }
                }
            }
        }
    }
    // Then cleanup of items whose users are gone.
    if before.selection_items.is_empty() {
        return;
    }
    let was_used: BTreeSet<u64> = users(before).into_keys().collect();
    let now = users(scene);
    let ops_now: BTreeSet<(u64, u64)> = scene
        .items
        .iter()
        .flat_map(|i| {
            i.mesh_stack
                .iter()
                .flat_map(|s| &s.ops)
                .map(move |op| (i.id, op.id))
        })
        .collect();
    // Items whose users were all ops that are gone now.
    let mut lost: BTreeSet<u64> = BTreeSet::new();
    for i in &before.items {
        for op in i.mesh_stack.iter().flat_map(|s| &s.ops) {
            if ops_now.contains(&(i.id, op.id)) {
                continue;
            }
            for l in &op.selection {
                before.selection_items.reach(l.item, &mut lost);
            }
        }
    }
    scene.selection_items.items.retain(|item| {
        !(lost.contains(&item.id) && was_used.contains(&item.id) && !now.contains_key(&item.id))
    });
}

/// The kind check for a selection row on op `i` of `ops` (PG-02): a
/// Select by Previous Operation must name an op lower in the same stack,
/// and a kit's rule must accept its values.
pub(crate) fn check_on(ops: &[MeshOp], i: usize, kind: &SelKind) -> crate::Result<()> {
    if let SelKind::Previous { source, .. } = kind
        && *source != 0
        && !ops[..i].iter().any(|o| o.id == *source)
    {
        return Err(
            "Select by Previous Operation needs an operation lower in the same stack".into(),
        );
    }
    if let SelKind::Kit(pick) = kind {
        pick.check()?;
    }
    Ok(())
}
