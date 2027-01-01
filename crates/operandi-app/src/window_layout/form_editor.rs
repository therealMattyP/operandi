//! The Form Editor (layouts stage 7, BEHAVIOR-LAYOUTS-STAGE7.md: LAY-83,
//! LAY-87, LAY-Q53, UIC-10, UIC-183, UIC-213..215).
//!
//! System > Form Editor opens a floating window (the `formEditor`
//! palette, UIC-183). The maintainer's redesign of 2026-12-20 (UIC-213)
//! made it three columns under one top bar:
//! - the top bar: search, Find on Screen (the next click on a button
//!   anywhere shows its form) and one + New for a menu, tool bar, toolbox
//!   form, pie or group, plus Import Pie;
//! - the Library (form_editor_library.rs): groups of forms by name, the id
//!   in grey, sub-forms under the form that places them. Groups are for
//!   tidiness only: a form's group is where its id's first word puts it
//!   unless the user moved it (`Layouts/form-groups.json`);
//! - the canvas (form_editor_canvas.rs): the selected form drawn the way it
//!   shows, edited on the drawing (click, drag, double-click a sub-form),
//!   with its path, Undo Edit, Revert and Try It above and the Add row
//!   below;
//! - the Inspector (form_editor_inspector.rs): what is selected, in
//!   folding sections.
//!
//! Every edit is an `operandi.form.*` registry command (class "ui") and
//! writes the user's copy over the shipped form (`FormStore::save`), the
//! same layering and undo as workbench edits (workbench.rs).
use crate::form::command_form::{
    self as cf, Control, End, Form, FormRef, IconMode, IconSize, Slot, Style,
};
use crate::unavailable::Gate;
use crate::workbench::{bound, control_name, index_arg, on_arg, set_attr, word};
use crate::*;
use operandi_core::command_runtime::CommandState;
use serde::{Deserialize, Serialize};

// UIC-308..313: the ring preview and slot editor for pies.
#[path = "form_editor_pie.rs"]
mod pie_editor;
// The redesign's three columns (UIC-213).
#[path = "form_editor_canvas.rs"]
mod canvas;
#[path = "form_editor_inspector.rs"]
mod inspector;
#[path = "form_editor_library.rs"]
mod library;
// Export All Forms / Import Forms (Jason, 2026-12-22).
#[path = "form_editor_backup.rs"]
pub(crate) mod backup;
#[path = "form_editor_copy.rs"]
pub(crate) mod copy;
#[path = "form_editor_dynamic.rs"]
pub(crate) mod dynamic;
#[path = "form_editor_key.rs"]
pub(crate) mod key;
#[path = "form_editor_link.rs"]
pub(crate) mod link;
#[path = "form_editor_macro.rs"]
mod macro_slot;
#[path = "form_editor_script.rs"]
mod script;

/// The Form Editor palette's hash (`layout.window hash:formEditor`).
pub(crate) const PALETTE: &str = "formEditor";

/// The groups file's name inside the data folder's Layouts folder.
const GROUPS_FILE: &str = "form-groups.json";

/// One group of forms (LAY-83: for tidiness only).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct Group {
    pub name: String,
    #[serde(default)]
    pub forms: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct GroupsFile {
    version: u32,
    #[serde(default)]
    groups: Vec<Group>,
}

/// The Form Editor's state for this session.
#[derive(Default)]
pub(crate) struct State {
    /// The search field's text.
    pub search: String,
    /// The selected form, and control by index (`None`: the form itself).
    pub selected: Option<(String, Option<usize>)>,
    /// Find Form is armed: the next clicked button selects its form.
    pub finding: bool,
    /// The form the tree last unfolded for the selection, and the search
    /// text the groups last unfolded for. Unfolding happens once, when
    /// these change, so a fold arrow always works (#1836).
    revealed: Option<String>,
    searched: String,
    /// Try It shows the selected form working under its drawing.
    pub preview: bool,
    /// The user's groups (`form-groups.json`).
    pub groups: Vec<Group>,
    groups_loaded: bool,
    /// The fields being typed in: (form, index, attr) -> text.
    drafts: BTreeMap<(String, Option<usize>, String), String>,
    /// + New's name field and what it makes.
    pub new_name: String,
    pub new_kind: NewKind,
    /// The Add row's command line and new sub-form name.
    pub add_line: String,
    pub add_sub: String,
    /// A control row being dragged: its form and index.
    drag: Option<(String, usize)>,
    /// Where things drew last frame (tests and the drag): a Library row
    /// by `<form>`, a group's header by `group:<name>`, a control on the
    /// canvas by `<form>#<i>`, a pie's ring slot by `<form>@<i>`.
    pub rects: BTreeMap<String, Rect>,
    /// A pie slot being dragged onto another (its pie and slot).
    pie_drag: Option<(String, usize)>,
    /// Browse Icons' search text (UIC-314).
    pub(crate) icon_search: String,
    /// A pie slot whose editor shows a command field, the sub-pie pick or
    /// the window pick before it holds one.
    pie_kind: Option<(String, usize, pie_editor::Kind)>,
    /// Import Forms asked whether to replace the user's copies.
    pub import: Option<backup::PendingImport>,
    /// Copy from Screen (form_editor_copy.rs): the form and place the
    /// next copied button goes.
    pub copy_to: Option<(String, usize)>,
}

/// What + New makes (UIC-213): a form of one kind, or a group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum NewKind {
    #[default]
    Menu,
    ToolBar,
    Toolbox,
    /// A toolbox whose tools follow the selection mode (form_editor_dynamic.rs).
    Dynamic,
    Pie,
    Group,
}

impl NewKind {
    pub(crate) const ALL: [NewKind; 6] = [
        NewKind::Menu,
        NewKind::ToolBar,
        NewKind::Toolbox,
        NewKind::Dynamic,
        NewKind::Pie,
        NewKind::Group,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            NewKind::Menu => "Menu",
            NewKind::ToolBar => "Tool Bar",
            NewKind::Toolbox => "Toolbox Form",
            NewKind::Dynamic => "Dynamic Toolbox",
            NewKind::Pie => "Pie",
            NewKind::Group => "Group",
        }
    }

    /// The new form's id's first word and style word (`None`: a group).
    fn form_words(self) -> Option<(&'static str, &'static str)> {
        match self {
            NewKind::Menu => Some(("menu", "menu")),
            NewKind::ToolBar => Some(("toolbar", "horizontal")),
            NewKind::Toolbox | NewKind::Dynamic => Some(("toolbox", "vertical")),
            NewKind::Pie => Some(("pie", "pie")),
            NewKind::Group => None,
        }
    }
}

/// The group a form's id puts it in when no user group holds it.
pub(crate) fn default_group(id: &str) -> &'static str {
    match id.split('.').next().unwrap_or_default() {
        "toolbox" => "Toolbox",
        "toolbar" => "Toolbars",
        "menu" => "Menus",
        "pie" => "Pies",
        _ => "Forms",
    }
}

fn style_named(name: &str) -> Option<Style> {
    serde_json::from_value(serde_json::Value::String(lower_first(name.trim()))).ok()
}
fn icons_named(name: &str) -> Option<IconMode> {
    serde_json::from_value(serde_json::Value::String(lower_first(name.trim()))).ok()
}
fn icon_size_named(name: &str) -> Option<IconSize> {
    serde_json::from_value(serde_json::Value::String(lower_first(name.trim()))).ok()
}
fn lower_first(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_lowercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}
fn json_word<T: Serialize>(v: &T) -> String {
    serde_json::to_value(v)
        .ok()
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default()
}

/// A form attribute set by `operandi.form.set` without `index:`.
fn set_form_attr(f: &mut Form, attr: &str, value: &str) -> std::result::Result<String, String> {
    let bad = |what: &str| format!("{attr}: \"{value}\" isn't one of {what}");
    let text = value.trim();
    let opt = || (!text.is_empty()).then(|| text.to_owned());
    match attr.to_ascii_lowercase().as_str() {
        "label" => f.label = text.to_owned(),
        "style" => {
            f.style = style_named(text)
                .ok_or_else(|| bad("vertical, horizontal, sheet, menu, flyout, hold, pie"))?
        }
        "icons" => f.icons = icons_named(text).ok_or_else(|| bad("icon, text, both"))?,
        "iconsize" => {
            f.icon_size = icon_size_named(text).ok_or_else(|| bad("small, normal, large"))?
        }
        // LAY-Q53: the "Customizable Workbench" setting.
        "workbench" => f.workbench = operandi_core::command_args::boolean("workbench", text)?,
        // Jason, 2026-12-24: any toolbox form can follow the selection mode.
        "dynamic" => {
            dynamic::set_dynamic(f, operandi_core::command_args::boolean("dynamic", text)?)?
        }
        "exported" => f.exported = operandi_core::command_args::boolean("exported", text)?,
        "compactkeys" => {
            f.compact_keys = operandi_core::command_args::boolean("compactKeys", text)?
        }
        "showwhen" => f.show_when = opt(),
        // UIC-214: the head/tail slot.
        "slot" => {
            f.slot = opt().map(|form| Slot {
                form,
                at: f.slot.as_ref().map_or(End::Tail, |s| s.at),
                sort: f.slot.as_ref().map_or(0, |s| s.sort),
            })
        }
        "slotat" => {
            let at = match text.to_ascii_lowercase().as_str() {
                "head" => End::Head,
                "tail" => End::Tail,
                _ => return Err(bad("head, tail")),
            };
            match &mut f.slot {
                Some(s) => s.at = at,
                None => return Err("Give the form a slot: first (the form it goes in)".into()),
            }
        }
        "slotsort" => {
            let sort: i32 = text
                .parse()
                .map_err(|_| format!("slotSort: \"{value}\" isn't a whole number"))?;
            match &mut f.slot {
                Some(s) => s.sort = sort,
                None => return Err("Give the form a slot: first (the form it goes in)".into()),
            }
        }
        "columns" => {
            f.columns = if text.is_empty() || text == "0" {
                None
            } else {
                Some(
                    text.parse()
                        .map_err(|_| format!("columns: \"{value}\" isn't a whole number"))?,
                )
            }
        }
        other => {
            return Err(format!(
                "No form attr \"{other}\" (label, style, icons, iconSize, workbench, dynamic, compactKeys, exported, showWhen, slot, slotAt, slotSort, columns, group)"
            ));
        }
    }
    Ok(format!("{}: {attr} set", f.id))
}

/// A form's controls (inline sub-forms included) name or run `needle`
/// (lower case).
fn mentions(f: &Form, needle: &str) -> bool {
    f.controls.iter().any(|c| {
        control_name(c).to_lowercase().contains(needle)
            || c.command
                .as_deref()
                .is_some_and(|l| l.to_lowercase().contains(needle))
            || c.variants.all().any(|v| match v {
                cf::Variant::Shown { label, line, .. } => {
                    label.to_lowercase().contains(needle) || line.to_lowercase().contains(needle)
                }
                cf::Variant::Line(line) => line.to_lowercase().contains(needle),
            })
            || matches!(&c.form, Some(FormRef::Inline(inner)) if mentions(inner, needle))
    })
}

/// Where form `address` (inline sub-forms included) runs `line`: the
/// address of the form holding that button and its place there, so Find
/// on Screen selects the button itself, even inside a row.
fn find_line(f: &Form, address: &str, line: &str) -> Option<(String, usize)> {
    f.controls.iter().enumerate().find_map(|(i, c)| {
        if c.command.as_deref().is_some_and(|l| l.trim() == line) {
            return Some((address.to_owned(), i));
        }
        match &c.form {
            Some(FormRef::Inline(inner)) => {
                find_line(inner, &crate::form::inline_path::child(address, i), line)
            }
            _ => None,
        }
    })
}

impl Operandi {
    fn groups_path(&self) -> PathBuf {
        self.environment
            .paths()
            .data_root()
            .join("Layouts")
            .join(GROUPS_FILE)
    }

    /// The user's groups, read once (at launch, or by the first command).
    pub(crate) fn load_form_groups(&mut self) {
        if std::mem::replace(&mut self.form_editor.groups_loaded, true) {
            return;
        }
        self.form_editor.groups = std::fs::read_to_string(self.groups_path())
            .ok()
            .and_then(|t| serde_json::from_str::<GroupsFile>(&t).ok())
            .map(|g| g.groups)
            .unwrap_or_default();
    }

    fn save_form_groups(&self) -> std::result::Result<(), String> {
        let path = self.groups_path();
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(&GroupsFile {
            version: 1,
            groups: self.form_editor.groups.clone(),
        })
        .map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// The group form `id` shows under.
    pub(crate) fn form_group(&self, id: &str) -> String {
        self.form_editor
            .groups
            .iter()
            .find(|g| g.forms.iter().any(|f| f == id))
            .map_or_else(
                // Pies sit together whatever their ids (UIC-308).
                || match (self.forms.kit_form(id), self.forms.get(id)) {
                    (Some(kit), _) => kit.kit_name.clone(),
                    (_, Some(f)) if f.style == Style::Pie => "Pies".to_owned(),
                    _ => default_group(id).to_owned(),
                },
                |g| g.name.clone(),
            )
    }

    /// The tree: each group and its form ids, filtered by the search.
    pub(crate) fn form_tree(&self) -> Vec<(String, Vec<String>)> {
        let needle = self.form_editor.search.trim().to_lowercase();
        let matches = |id: &str| {
            if needle.is_empty() {
                return true;
            }
            let Some(f) = self.forms.get(id) else {
                return false;
            };
            id.to_lowercase().contains(&needle)
                || f.label.to_lowercase().contains(&needle)
                || mentions(f, &needle)
        };
        let mut names: Vec<String> = ["Toolbox", "Toolbars", "Menus", "Pies", "Forms"]
            .map(str::to_owned)
            .into_iter()
            .collect();
        let kits = self.forms.kit_forms().map(|k| &k.kit_name);
        for name in kits.chain(self.form_editor.groups.iter().map(|g| &g.name)) {
            if !names.contains(name) {
                names.push(name.clone());
            }
        }
        names
            .into_iter()
            .filter_map(|name| {
                let ids: Vec<String> = self
                    .forms
                    .ids()
                    .into_iter()
                    .filter(|id| self.form_group(id) == name && matches(id))
                    .map(str::to_owned)
                    .collect();
                let user_group = self.form_editor.groups.iter().any(|g| g.name == name);
                (!ids.is_empty() || (user_group && needle.is_empty())).then_some((name, ids))
            })
            .collect()
    }

    /// The form a command acts on: `given`, else the selected one.
    fn editor_form(&self, given: Option<&str>) -> std::result::Result<String, String> {
        given
            .map(str::to_owned)
            .or_else(|| self.form_editor.selected.as_ref().map(|(f, _)| f.clone()))
            .ok_or_else(|| "Give form: (or select a form in the Form Editor)".to_owned())
    }

    /// `operandi.form.*` (layouts stage 7): one handler reads the command.
    pub(crate) fn form_command(&mut self, name: &str, rest: &str) {
        let result = self.form_run(name, rest);
        match result {
            Ok(status) => self.status = status,
            Err(e) => {
                self.last_failure = Some(e.clone());
                self.status = e;
            }
        }
    }

    fn form_run(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        self.load_form_groups();
        match name {
            "operandi.form.newgroup" => self.form_run_new_group(name, rest),
            "operandi.form.new" => self.form_run_new(name, rest),
            "operandi.form.add" => self.form_run_add(name, rest),
            "operandi.form.addform" => self.form_run_add_form(name, rest),
            "operandi.form.adddivider" => self.form_run_add_divider(name, rest),
            "operandi.form.addrow" => self.form_run_add_row(name, rest),
            "operandi.form.move" => self.form_run_move(name, rest),
            "operandi.form.set" => self.form_run_set(name, rest),
            "operandi.form.delete" => self.form_run_delete(name, rest),
            "operandi.form.select" => self.form_run_select(name, rest),
            "operandi.form.find" => self.form_run_find(name, rest),
            "operandi.form.copybutton" => self.form_run_copy_button(name, rest),
            "operandi.form.makecopy" => self.form_run_make_copy(name, rest),
            "operandi.form.assignkey" => self.form_run_assign_key(name, rest),
            "operandi.form.preview" => self.form_run_preview(name, rest),
            "operandi.form.export" => self.form_run_export(name, rest),
            "operandi.form.exportall" => self.form_run_export_all(name, rest),
            "operandi.form.importall" => self.form_run_import_all(name, rest),
            other => Err(format!("{other} isn't a form command")),
        }
    }

    /// `operandi.form.newGroup`: an empty group in the tree.
    fn form_run_new_group(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["name"])?;
        let group = a[0]
            .clone()
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty())
            .ok_or("Give name: (the new group's name)")?;
        if self.form_tree().iter().any(|(g, _)| *g == group) {
            return Err(format!("There is a group called {group} already"));
        }
        self.form_editor.groups.push(Group {
            name: group.clone(),
            forms: Vec::new(),
        });
        self.save_form_groups()?;
        Ok(format!("New group {group}"))
    }

    /// `operandi.form.new`: a new, empty form of the user's (a pie gets its eight slots).
    fn form_run_new(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["id", "label", "style", "group", "preset"])?;
        let id = a[0]
            .clone()
            .map(|n| n.trim().to_owned())
            .filter(|n| !n.is_empty())
            .ok_or("Give id: (the new form's id, e.g. my.tools)")?;
        if self.forms.get(&id).is_some() {
            return Err(format!("There is a form called {id} already"));
        }
        let style = match a[2].as_deref() {
            Some(s) => style_named(s).ok_or_else(|| format!("style: {s} isn't a form style"))?,
            None => Style::Vertical,
        };
        // UIC-308/309: a new pie starts with eight empty slots.
        let pie = style == Style::Pie;
        let dynamic = match a[4].as_deref().map(str::trim) {
            None | Some("") => false,
            Some(p) if p.eq_ignore_ascii_case(dynamic::PRESET) => true,
            Some(p) => return Err(format!("preset: {p} isn't one ({})", dynamic::PRESET)),
        };
        let form = Form {
            version: cf::FORM_VERSION,
            id: id.clone(),
            label: a[1].clone().unwrap_or_else(|| id.clone()),
            style,
            icons: if pie {
                crate::pie_forms::NEW_PIE_ICONS
            } else {
                IconMode::default()
            },
            icon_size: IconSize::default(),
            exported: false,
            show_when: None,
            slot: None,
            columns: None,
            workbench: false,
            compact_keys: false,
            controls: if pie {
                crate::pie_forms::new_pie_controls()
            } else if dynamic {
                dynamic::controls()
            } else {
                Vec::new()
            },
        };
        self.forms.save(form)?;
        if let Some(group) = a[3].clone() {
            self.set_form_group(&id, &group)?;
        }
        self.form_editor.selected = Some((id.clone(), None));
        Ok(format!("New form {id}"))
    }

    /// `operandi.form.add`: a button running a command line.
    fn form_run_add(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["line", "label", "form", "index"])?;
        let line = a[0]
            .clone()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .ok_or("Give line: (the command line the button runs)")?;
        let id = self.editor_form(a[2].as_deref())?;
        let at = a[3]
            .as_deref()
            .map(|i| index_arg(Some(i), "index"))
            .transpose()?;
        let control = Control {
            command: Some(line),
            label: a[1].clone().unwrap_or_default(),
            ..Default::default()
        };
        self.form_insert(&id, at, control)
    }

    /// `operandi.form.addForm`: another form placed as a sub-form.
    fn form_run_add_form(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["sub", "form", "index"])?;
        let sub = a[0]
            .clone()
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .ok_or("Give sub: (the id of the form to place)")?;
        let id = self.editor_form(a[1].as_deref())?;
        if sub == id {
            return Err("A form can't hold itself".into());
        }
        if self.forms.get(&sub).is_none() {
            return Err(format!("No form called {sub}"));
        }
        let at = a[2]
            .as_deref()
            .map(|i| index_arg(Some(i), "index"))
            .transpose()?;
        let control = Control {
            form: Some(FormRef::Id(sub)),
            ..Default::default()
        };
        self.form_insert(&id, at, control)
    }

    /// `operandi.form.addDivider`: a divider at index:, else the end.
    fn form_run_add_divider(
        &mut self,
        name: &str,
        rest: &str,
    ) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["label", "form", "index"])?;
        let id = self.editor_form(a[1].as_deref())?;
        let at = a[2]
            .as_deref()
            .map(|i| index_arg(Some(i), "index"))
            .transpose()?;
        let control = Control {
            divider: Some(a[0].clone().unwrap_or_default()),
            ..Default::default()
        };
        self.form_insert(&id, at, control)
    }

    /// `operandi.form.addRow`: an empty row of buttons, written inside
    /// the form (a toolbox tab's row), at index:, else the end. Buttons
    /// go in it with `operandi.form.add form:<form>#<its place>`.
    fn form_run_add_row(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["form", "index"])?;
        let id = self.editor_form(a[0].as_deref())?;
        let at = a[1]
            .as_deref()
            .map(|i| index_arg(Some(i), "index"))
            .transpose()?;
        let row = Form {
            version: cf::FORM_VERSION,
            id: String::new(),
            label: String::new(),
            style: Style::Horizontal,
            // Labels as its form shows them (Jason 2026-12-22: a lone
            // Bevel in a row showed no label in an icons-and-text form).
            icons: self.form_at(&id).map_or(IconMode::Icon, |f| f.icons),
            icon_size: IconSize::default(),
            exported: false,
            show_when: None,
            slot: None,
            columns: None,
            workbench: false,
            compact_keys: false,
            controls: Vec::new(),
        };
        let control = Control {
            form: Some(FormRef::Inline(Box::new(row))),
            ..Default::default()
        };
        self.form_insert(&id, at, control)
    }

    /// `operandi.form.move`: a control to another place (the drag). With
    /// `toForm:` it goes into another part of the same form: a button from
    /// one row of a toolbox tab to another (inline_path.rs addresses).
    fn form_run_move(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["from", "to", "form", "toForm"])?;
        let from = index_arg(a[0].as_deref(), "from")?;
        let to = index_arg(a[1].as_deref(), "to")?;
        let id = self.editor_form(a[2].as_deref())?;
        if let Some(dest) = a[3].clone().filter(|d| d.trim() != id) {
            return self.form_move_between(&id, from, dest.trim(), to);
        }
        let status = self.form_edit(&id, |f| {
            let n = f.controls.len();
            if from >= n || to >= n {
                return Err(format!(
                    "{id} has {n} controls (0 to {})",
                    n.saturating_sub(1)
                ));
            }
            let c = f.controls.remove(from);
            let name = control_name(&c);
            f.controls.insert(to, c);
            Ok(format!("Moved {name}"))
        })?;
        if let Some((f, Some(i))) = &mut self.form_editor.selected
            && *f == id
            && *i == from
        {
            *i = to;
        }
        Ok(status)
    }

    /// The `toForm:` move: control `from` of `id` to place `to` of `dest`,
    /// both parts of one saved form; the moved control stays selected.
    fn form_move_between(
        &mut self,
        id: &str,
        from: usize,
        dest: &str,
        to: usize,
    ) -> std::result::Result<String, String> {
        use crate::form::inline_path as ip;
        let (root, from_places) = ip::split(id).ok_or_else(|| format!("No form called {id}"))?;
        let (dest_root, to_places) =
            ip::split(dest).ok_or_else(|| format!("No form called {dest}"))?;
        if root != dest_root {
            return Err(
                "A control moves only within one form; add it to the other form instead".into(),
            );
        }
        if self.forms.get(dest).is_none() {
            return Err(format!("No form called {dest}"));
        }
        let root = root.to_owned();
        let mut placed = None;
        let status = self.form_edit(&root, |f| {
            let name = ip::walk(f, &from_places)
                .and_then(|s| s.controls.get(from))
                .map(control_name)
                .unwrap_or_default();
            placed = Some(ip::move_between(f, &from_places, from, &to_places, to)?);
            Ok(format!("Moved {name}"))
        })?;
        if let Some((at, places)) = placed {
            let address = places
                .iter()
                .fold(root.clone(), |out, place| ip::child(&out, *place));
            self.form_editor.selected = Some((address, Some(at)));
        }
        Ok(status)
    }

    /// `operandi.form.set`: a property of a control, or of the form itself.
    fn form_run_set(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["attr", "value", "index", "form"])?;
        let attr = a[0].clone().ok_or("Give attr: (a property's name)")?;
        let value = a[1].clone().unwrap_or_default();
        let id = self.editor_form(a[3].as_deref())?;
        let index = a[2]
            .as_deref()
            .map(|i| index_arg(Some(i), "index"))
            .transpose()?;
        match index {
            None if attr.eq_ignore_ascii_case("group") => {
                self.set_form_group(&id, &value)?;
                Ok(format!("{id} is in {}", self.form_group(&id)))
            }
            None => self.form_edit(&id, |f| set_form_attr(f, &attr, &value)),
            Some(index) => self.form_edit(&id, |f| {
                let c = f
                    .controls
                    .get_mut(index)
                    .ok_or_else(|| format!("{id} has no control {index}"))?;
                set_attr(c, &attr, &value)
            }),
        }
    }

    /// `operandi.form.delete`: a control.
    fn form_run_delete(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["index", "form"])?;
        let index = index_arg(a[0].as_deref(), "index")?;
        let id = self.editor_form(a[1].as_deref())?;
        let status = self.form_edit(&id, |f| {
            if index >= f.controls.len() {
                return Err(format!("{id} has no control {index}"));
            }
            let c = f.controls.remove(index);
            Ok(format!("Deleted {}", control_name(&c)))
        })?;
        if let Some((f, sel)) = &mut self.form_editor.selected
            && *f == id
        {
            *sel = None;
        }
        Ok(status)
    }

    /// `operandi.form.select`: Show in Form Editor.
    fn form_run_select(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["form", "index"])?;
        let id = a[0]
            .clone()
            .ok_or("Give form: (the form to show in the Form Editor)")?;
        if self.forms.get(&id).is_none() {
            return Err(format!("No form called {id}"));
        }
        let index = a[1]
            .as_deref()
            .map(|i| index_arg(Some(i), "index"))
            .transpose()?;
        self.form_editor.selected = Some((id.clone(), index));
        self.form_editor.search.clear();
        self.set_palette_open(PALETTE, true)?;
        Ok(format!("Form Editor: {id}"))
    }

    /// `operandi.form.find`: Find Form on or off.
    fn form_run_find(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["on"])?;
        let on = on_arg(a[0].as_deref())?.unwrap_or(!self.form_editor.finding);
        self.form_editor.finding = on;
        Ok(if on {
            "Find Form: click a button to show its form (Esc stops)".into()
        } else {
            "Find Form is off".into()
        })
    }

    /// `operandi.form.preview`: Preview Form on or off.
    fn form_run_preview(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["on", "form"])?;
        if let Some(id) = a[1].clone() {
            if self.forms.get(&id).is_none() {
                return Err(format!("No form called {id}"));
            }
            self.form_editor.selected = Some((id, None));
        }
        if self.form_editor.selected.is_none() {
            return Err("Select a form to preview".into());
        }
        let on = on_arg(a[0].as_deref())?.unwrap_or(!self.form_editor.preview);
        self.form_editor.preview = on;
        Ok(if on {
            "Preview Form on"
        } else {
            "Preview Form off"
        }
        .into())
    }

    /// `operandi.form.export`: the form saved to its own file.
    fn form_run_export(&mut self, name: &str, rest: &str) -> std::result::Result<String, String> {
        let a = bound(name, rest, &["form", "filename"])?;
        let id = self.editor_form(a[0].as_deref())?;
        let form = self
            .forms
            .get(&id)
            .cloned()
            .ok_or_else(|| format!("No form called {id}"))?;
        let path = match a[1].clone().filter(|p| !p.trim().is_empty()) {
            Some(p) => PathBuf::from(p.trim()),
            // Provisional (LAY-Q67): the data folder's Saved Forms.
            None => self
                .environment
                .paths()
                .data_root()
                .join("Saved Forms")
                .join(cf::file_name(&id)),
        };
        if let Some(folder) = path.parent()
            && !folder.as_os_str().is_empty()
        {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        // UIC-314: custom icon files go along, beside the form.
        let mut form = form;
        crate::form_icons::copy_icons_beside(&mut form, &path)?;
        std::fs::write(&path, form.to_json()).map_err(|e| format!("Couldn't save {id}: {e}"))?;
        Ok(format!("Saved form {id} to {}", path.display()))
    }

    /// Insert `control` into form `id` at `at` (the end without it).
    fn form_insert(
        &mut self,
        id: &str,
        at: Option<usize>,
        control: Control,
    ) -> std::result::Result<String, String> {
        let name = control_name(&control);
        let mut placed = 0;
        let status = self.form_edit(id, |f| {
            let at = at.unwrap_or(f.controls.len()).min(f.controls.len());
            f.controls.insert(at, control);
            placed = at;
            Ok(format!("Added {name} to {}", f.id))
        })?;
        self.form_editor.selected = Some((id.to_owned(), Some(placed)));
        Ok(status)
    }

    /// Put form `id` in group `name` (an empty name: its default group).
    fn set_form_group(&mut self, id: &str, name: &str) -> std::result::Result<(), String> {
        for g in &mut self.form_editor.groups {
            g.forms.retain(|f| f != id);
        }
        let name = name.trim();
        if !name.is_empty() && name != default_group(id) {
            match self.form_editor.groups.iter_mut().find(|g| g.name == name) {
                Some(g) => g.forms.push(id.to_owned()),
                None => self.form_editor.groups.push(Group {
                    name: name.to_owned(),
                    forms: vec![id.to_owned()],
                }),
            }
        }
        self.save_form_groups()
    }

    /// The registry's answers for the form commands (UIC-223).
    pub(crate) fn form_state(&self, name: &str, _rest: &str) -> CommandState {
        match name {
            "operandi.form.find" => CommandState::lit(self.form_editor.finding),
            "operandi.form.copyButton" => CommandState::lit(self.form_editor.copy_to.is_some()),
            "operandi.form.preview" => {
                if self.form_editor.selected.is_none() {
                    CommandState::unless(Some("Select a form to preview"))
                } else {
                    CommandState::lit(self.form_editor.preview)
                }
            }
            _ => CommandState::default(),
        }
    }

    /// Find Form (LAY-83): a clicked button's line selects the form it is
    /// in instead of running. True when it was taken.
    pub(crate) fn form_editor_take_find(&mut self, line: &str) -> bool {
        if !self.form_editor.finding || !self.workbench_clicked_now() {
            return false;
        }
        let line = line.trim();
        if line.to_ascii_lowercase().starts_with("operandi.form.") {
            return false;
        }
        // The toolbox tab showing first, then the other forms by id.
        let showing = self.tab_form(self.category);
        let found = std::iter::once(showing.as_str())
            .chain(self.forms.ids())
            .find_map(|id| find_line(self.forms.get(id)?, id, line));
        self.form_editor.finding = false;
        match found {
            Some((id, index)) => {
                self.form_editor.selected = Some((id.clone(), Some(index)));
                self.form_editor.search.clear();
                let _ = self.set_palette_open(PALETTE, true);
                self.status = format!("Find Form: {id}");
            }
            None => self.status = format!("Find Form: no form runs {line}"),
        }
        true
    }

    /// Esc ends Find Form.
    pub(crate) fn form_editor_frame_begin(&mut self, ctx: &Context) {
        if self.form_editor.finding
            && ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape))
        {
            self.form_editor.finding = false;
            self.status = "Find Form is off".into();
        }
    }

    // ------------------------------------------------------ drawing

    /// The Library's, canvas's and Inspector's widths at most and least.
    const LIBRARY_WIDTH: (f32, f32) = (190., 300.);
    const INSPECTOR_WIDTH: (f32, f32) = (240., 340.);
    /// The middle keeps room for a toolbox column (260) and its margins;
    /// past that it gives up its space first, so the Inspector keeps the
    /// width its controls need (Jason, 2026-12-22: the Inspector wrapped
    /// and cut off Advanced while the middle had room to spare).
    const CANVAS_MIN_WIDTH: f32 = 280.;
    /// How narrow the Library gets before the Inspector gives way too:
    /// its names truncate, the Inspector's buttons would wrap.
    const LIBRARY_SQUEEZE_WIDTH: f32 = 150.;
    /// How narrow a side column may get while it gives way.
    const SIDE_MIN_WIDTH: f32 = 120.;

    /// The Library's and the Inspector's widths in `room` (the window
    /// less the gaps), from the widths they'd like: the canvas gives way
    /// to its minimum, then the Library to `LIBRARY_SQUEEZE_WIDTH`, then
    /// both by the same share, but not below `SIDE_MIN_WIDTH`.
    pub(crate) fn side_widths(room: f32, left: f32, right: f32) -> (f32, f32) {
        let sides = (room - Self::CANVAS_MIN_WIDTH).max(0.);
        if left + right <= sides {
            return (left, right);
        }
        let squeezed = left.min(Self::LIBRARY_SQUEEZE_WIDTH);
        if squeezed + right <= sides {
            return (sides - right, right);
        }
        let share = sides / (squeezed + right);
        (
            (squeezed * share).max(Self::SIDE_MIN_WIDTH),
            (right * share).max(Self::SIDE_MIN_WIDTH),
        )
    }

    /// The Form Editor's window contents: the top bar, then the Library,
    /// the canvas and the Inspector side by side (UIC-213).
    pub(crate) fn form_editor_ui(&mut self, ui: &mut Ui) {
        self.load_form_groups();
        self.form_editor.rects.clear();
        self.form_editor_top_bar(ui);
        ui.separator();
        let full = ui.available_rect_before_wrap();
        let (lmin, lmax) = Self::LIBRARY_WIDTH;
        let (_, imax) = Self::INSPECTOR_WIDTH;
        let gap = 8.;
        let (left_w, right_w) = Self::side_widths(
            full.width() - 2. * gap,
            (full.width() * 0.22).clamp(lmin, lmax),
            // The Inspector always asks for its full width: the canvas
            // has the spare room, not the Inspector.
            imax,
        );
        let left = Rect::from_min_size(full.min, vec2(left_w, full.height()));
        let right = Rect::from_min_max(pos2(full.right() - right_w, full.top()), full.max);
        let middle = Rect::from_min_max(
            pos2(left.right() + gap, full.top()),
            pos2(right.left() - gap, full.bottom()),
        );
        let line = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter()
            .vline(left.right() + gap / 2., full.y_range(), line);
        ui.painter()
            .vline(right.left() - gap / 2., full.y_range(), line);
        // Each column keeps to its own strip, so a narrow one cuts its
        // contents off instead of drawing over its neighbour.
        let mut l = ui.new_child(egui::UiBuilder::new().max_rect(left));
        l.set_clip_rect(left.intersect(ui.clip_rect()));
        self.form_editor_library(&mut l);
        let mut m = ui.new_child(egui::UiBuilder::new().max_rect(middle));
        m.set_clip_rect(middle.intersect(ui.clip_rect()));
        self.form_editor_canvas(&mut m);
        let mut r = ui.new_child(egui::UiBuilder::new().max_rect(right));
        r.set_clip_rect(right.intersect(ui.clip_rect()));
        egui::ScrollArea::vertical()
            .id_salt("form-editor-inspector")
            .auto_shrink([false, false])
            .show(&mut r, |ui| self.form_editor_inspector(ui));
        ui.allocate_rect(full, Sense::hover());
        if ui.input(|i| !i.pointer.any_down()) {
            self.form_editor.drag = None;
        }
    }

    /// Search, Find on Screen and + New.
    fn form_editor_top_bar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let edit = ui.add(
                crate::controls::field_edit::singleline(&mut self.form_editor.search)
                    .hint_text("Search forms, labels and commands")
                    .desired_width(260.),
            );
            crate::numeric_tab::register(ui, &edit, None);
            let finding = self.form_editor.finding;
            if ui
                .add(crate::theme::lit::button(Button::new("Find on Screen"), finding))
                .on_hover_text("Click a button anywhere to show its form here (Esc stops)")
                .clicked()
            {
                self.execute("operandi.form.find");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                egui::containers::menu::MenuButton::new("+ New")
                    .config(canvas::popover())
                    .ui(ui, |ui| self.form_editor_new_menu(ui));
                // Jason, 2026-12-22: all your forms in one file and back.
                ui.menu_button("Backup ▾", |ui| {
                    if ui
                        .button("Export All Forms…")
                        .on_hover_text("Saves every form you changed or made, with your groups and icons, to one file")
                        .clicked()
                    {
                        self.execute("operandi.form.exportAll");
                        ui.close();
                    }
                    if ui
                        .button("Import Forms…")
                        .on_hover_text("Reads a file saved with Export All Forms")
                        .clicked()
                    {
                        self.execute("operandi.form.importAll");
                        ui.close();
                    }
                });
            });
        });
    }

    /// + New's pop-up: what to make, its name, Make; and Import Pie.
    fn form_editor_new_menu(&mut self, ui: &mut Ui) {
        ui.set_min_width(260.);
        ui.horizontal_wrapped(|ui| {
            for kind in NewKind::ALL {
                let on = self.form_editor.new_kind == kind;
                if ui
                    .add(crate::theme::lit::button(Button::new(kind.label()), on))
                    .clicked()
                {
                    self.form_editor.new_kind = kind;
                }
            }
        });
        let edit = ui.add(
            crate::controls::field_edit::singleline(&mut self.form_editor.new_name)
                .hint_text("Name")
                .desired_width(240.),
        );
        crate::numeric_tab::register(ui, &edit, None);
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        let name = self.form_editor.new_name.trim().to_owned();
        let why = name.is_empty().then_some("Give it a name");
        if (ui.gated(why, Button::new("Make")).clicked() || enter) && !name.is_empty() {
            self.form_editor.new_name.clear();
            self.form_editor_make(self.form_editor.new_kind, &name);
            ui.close();
        }
        ui.separator();
        // UIC-312: a pie file with its sub-pies.
        if ui
            .button("Import Pie…")
            .on_hover_text("Reads a pie file written by Export Pie")
            .clicked()
        {
            self.execute("operandi.pie.import");
            ui.close();
        }
    }

    /// Makes a new form of `kind` called `name` (its id from the name), or
    /// a group; a new form opens on the canvas.
    pub(crate) fn form_editor_make(&mut self, kind: NewKind, name: &str) {
        let Some((first, style)) = kind.form_words() else {
            self.execute(&format!("operandi.form.newGroup name:{}", word(name)));
            return;
        };
        let id = self.unused_form_id(&format!("{first}.{}", canvas::slug(name)));
        let preset = if kind == NewKind::Dynamic {
            format!(" preset:{}", dynamic::PRESET)
        } else {
            String::new()
        };
        self.execute(&format!(
            "operandi.form.new id:{id} label:{} style:{style}{preset}",
            word(name)
        ));
    }

    /// The selected form when the selection moved to it since last frame
    /// (the tree unfolds it once), else `None`.
    fn form_editor_reveal(&mut self) -> Option<String> {
        let form = self
            .form_editor
            .selected
            .as_ref()
            .map(|(f, _)| crate::form::inline_path::root(f).to_owned());
        if form == self.form_editor.revealed {
            return None;
        }
        self.form_editor.revealed.clone_from(&form);
        form
    }

    /// A text property: typed, set when Enter is pressed or it loses focus.
    fn form_text_field(
        &mut self,
        ui: &mut Ui,
        label: &str,
        form: &str,
        index: Option<usize>,
        attr: &str,
        current: &str,
    ) {
        let key = (form.to_owned(), index, attr.to_owned());
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new(label));
            let mut text = self
                .form_editor
                .drafts
                .get(&key)
                .cloned()
                .unwrap_or_else(|| current.to_owned());
            let r = ui.add(
                crate::controls::field_edit::singleline(&mut text)
                    .desired_width(ui.available_width()),
            );
            crate::numeric_tab::register(ui, &r, None);
            if r.changed() {
                self.form_editor.drafts.insert(key.clone(), text.clone());
            }
            if r.lost_focus() {
                self.form_editor.drafts.remove(&key);
                if text != current {
                    self.form_set(form, index, attr, &text);
                }
            }
        });
    }

    /// A setting that holds a command line (#2777): its name above a box
    /// as wide as the Inspector, which wraps to show the whole line. Set
    /// as [`Self::form_text_field`] is.
    fn form_command_field(
        &mut self,
        ui: &mut Ui,
        label: &str,
        form: &str,
        index: Option<usize>,
        attr: &str,
        current: &str,
    ) {
        let key = (form.to_owned(), index, attr.to_owned());
        if let Some(line) = self.command_draft(ui, label, &key, current)
            && line != current
        {
            self.form_set(form, index, attr, &line);
        }
    }

    /// The command box for draft `key`: what was typed, once it is
    /// accepted. Esc drops it (UIC-51).
    fn command_draft(
        &mut self,
        ui: &mut Ui,
        label: &str,
        key: &(String, Option<usize>, String),
        current: &str,
    ) -> Option<String> {
        ui.label(label);
        let drafts = &mut self.form_editor.drafts;
        let mut text = drafts.get(key).cloned().unwrap_or_else(|| current.into());
        let width = ui.available_width();
        let r = crate::controls::field_edit::add_command_line(ui, &mut text, "Command line", width);
        crate::numeric_tab::register(ui, &r, None);
        if r.changed() {
            drafts.insert(key.clone(), text.clone());
        }
        self.form_editor.rects.insert(label.to_owned(), r.rect);
        if !r.lost_focus() {
            return None;
        }
        self.form_editor.drafts.remove(key);
        crate::numeric_tab::accepted(&r).then_some(text)
    }

    fn form_set(&mut self, form: &str, index: Option<usize>, attr: &str, value: &str) {
        let index = index.map(|i| format!(" index:{i}")).unwrap_or_default();
        self.execute(&format!(
            "operandi.form.set attr:{attr} value:{}{index} form:{form}",
            word(value)
        ));
    }

    // A property row's form, control and attr name plus its own look.
    #[allow(clippy::too_many_arguments)]
    fn form_choice(
        &mut self,
        ui: &mut Ui,
        label: &str,
        form: &str,
        index: Option<usize>,
        attr: &str,
        current: &str,
        choices: &[&str],
    ) {
        ui.horizontal(|ui| {
            ui.add_sized([96., 18.], egui::Label::new(label));
            let mut picked = None;
            ComboBox::from_id_salt(("form-choice", form, index, attr))
                .selected_text(current)
                .show_ui(ui, |ui| {
                    for c in choices {
                        if ui.selectable_label(*c == current, *c).clicked() {
                            picked = Some(*c);
                        }
                    }
                });
            if let Some(c) = picked
                && c != current
            {
                self.form_set(form, index, attr, c);
            }
        });
    }

    /// The tool bar's button looks in this layout (the maintainer,
    /// 2026-11-30; TMB-03, TMB-11): Compact's and Collapsed's, each Icons
    /// only, Icons + Text or Text only, and Same as Open for Collapsed. They belong to the layout, not to
    /// a form, so every tab's form shows the same pair; picking one runs
    /// `operandi.toolbox.buttons` (UIC-225: a UI command) like a key or a
    /// script would.
    fn tool_bar_looks(&mut self, ui: &mut Ui) {
        use crate::toolbar_mode::{BarButtons, ToolbarMode};
        ui.add_space(6.);
        ui.label(RichText::new("Tool Bar Buttons").strong())
            .on_hover_text("How the tool bar's buttons look in Compact and in Collapsed, saved with this layout");
        for mode in [ToolbarMode::Compact, ToolbarMode::Collapsed] {
            let Some(now) = self.bar_buttons(mode) else {
                continue;
            };
            ui.horizontal(|ui| {
                ui.add_sized([96., 18.], egui::Label::new(mode.label()));
                let mut picked = None;
                ComboBox::from_id_salt(("form-editor-bar-buttons", mode.label()))
                    .selected_text(now.label())
                    .show_ui(ui, |ui| {
                        for &look in BarButtons::choices(mode) {
                            if ui.selectable_label(look == now, look.label()).clicked() {
                                picked = Some(look);
                            }
                        }
                    })
                    .response
                    .on_hover_text(format!(
                        "The {} tool bar's buttons in this layout: the icon, the icon and the name, or the name{}",
                        mode.label(),
                        if mode == ToolbarMode::Collapsed {
                            ", one tool to a row, or the same rows as Open"
                        } else {
                            ""
                        }
                    ));
                if let Some(look) = picked
                    && look != now
                {
                    self.execute(&format!(
                        "operandi.toolbox.buttons {} {}",
                        mode.label().to_lowercase(),
                        look.word()
                    ));
                }
            });
        }
        ui.add_space(6.);
    }
}
