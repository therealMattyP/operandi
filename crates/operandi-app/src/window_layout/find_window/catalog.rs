//! The commands Find lists: every button of the tool bar's forms and every
//! menu entry, once each, with the name, icon and key they show there;
//! `lists.rs` adds the kits', the falloffs and the menus' live lists.
use crate::form::command_form::{Control, Form, FormRef};
use crate::icons::Icon;
use crate::input_devices::input;
use crate::tool_info;
use crate::window_layout::show_where::identity;
use crate::*;
use operandi_core::tool_card::Takes;

/// The selection modes a command works in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Modes(u8);

impl Modes {
    pub(super) const EVERY: Modes = Modes(0b1111);
    pub(super) const LISTED: [Mode; 4] = [Mode::Vertex, Mode::Edge, Mode::Polygon, Mode::Item];

    fn bit(mode: Mode) -> u8 {
        match mode {
            Mode::Vertex => 1,
            Mode::Edge => 2,
            Mode::Polygon => 4,
            Mode::Item | Mode::Center | Mode::Pivot => 8,
        }
    }

    pub(super) fn only(mode: Mode) -> Modes {
        Modes(Self::bit(mode))
    }

    pub(super) fn has(self, mode: Mode) -> bool {
        self.0 & Self::bit(mode) != 0
    }

    /// The modes the app offers `action` in; `None` when it doesn't depend
    /// on the mode.
    fn of_action(action: &str) -> Option<Modes> {
        let bits = Self::LISTED
            .into_iter()
            .filter(|&m| input::available(action, m, false))
            .fold(0, |bits, m| bits | Self::bit(m));
        (bits != 0 && Modes(bits) != Self::EVERY).then_some(Modes(bits))
    }
}

/// One command Find can run.
#[derive(Clone, Debug)]
pub(super) struct CommandRow {
    pub name: String,
    /// The tab or menu it was found in.
    pub place: String,
    /// Other names it answers to, such as the one it had before: they find
    /// it, but the row doesn't show them.
    pub also: String,
    /// The line it runs, as its button does.
    pub line: String,
    /// The Input Map action whose key it shows.
    pub keys: String,
    pub icon: Option<Icon>,
    /// A kit's own picture file, worn instead of `icon`.
    pub picture: Option<String>,
    pub modes: Modes,
    /// The component tab it sits on: the mode it needs when `modes` doesn't
    /// say and it can't run in the current one.
    pub tab_mode: Option<Mode>,
    /// A tool that works out its points or edges from any selection itself
    /// (selection_inference.rs), so it needs no converting first.
    pub infers: bool,
    /// It starts a tool, so an open tool is simply left for it.
    pub starts_tool: bool,
    /// A panel, layout or file to open, not a command: it has a section of
    /// its own and isn't offered again as a recent command.
    pub window: bool,
}

/// The tool bar's tabs in the order they are searched, so a command on
/// several is found where it is at home; the menus follow.
const TABS: [&str; 15] = [
    "toolbox.vertex",
    "toolbox.edge",
    "toolbox.polygon",
    "toolbox.items",
    "toolbox.create",
    "toolbox.edit",
    "toolbox.select",
    "toolbox.deform",
    "toolbox.duplicate",
    "toolbox.curve",
    "toolbox.topology",
    "toolbox.center",
    "toolbox.pivot",
    "toolbox.uv",
    "toolbox.sculpt",
];

/// Menus that belong to a clicked row or to the UV view's own pointer
/// position, so they mean nothing here; the UV tab has the UV commands.
const NOT_LISTED: [&str; 2] = ["menu.items.row", "menu.uv."];

/// What the lines Find leaves out start with: the tool bar's look, and the
/// buttons that only say that their tool isn't built yet.
const LEFT_OUT: [&str; 3] = [
    "operandi.toolbox",
    "operandi.paint.notyet",
    "operandi.paint.unavailable",
];

/// Sub-forms nest at most this deep, so a form holding itself stops.
const MAX_DEPTH: usize = 8;

fn tab_mode(form: &str) -> Option<Mode> {
    match form {
        "toolbox.vertex" => Some(Mode::Vertex),
        "toolbox.edge" => Some(Mode::Edge),
        "toolbox.polygon" => Some(Mode::Polygon),
        _ => None,
    }
}

/// A command line written as a phrase ("Edge Bevel"), not a script
/// command ("poly.flip") or one with arguments.
fn is_phrase(line: &str) -> bool {
    !line.trim_end_matches('.').contains(['.', ':', '@'])
}

/// The name a row shows. A tab's short label says less without its tab, so
/// "Collapse" on the Edge tab reads "Edge Collapse", its command's phrase.
fn full_name(label: &str, line: &str) -> String {
    let short = label.trim_end_matches(['.', '…', ' ']);
    let dots = if short.len() < label.len() { "…" } else { "" };
    let says_more = is_phrase(line)
        && line.len() > short.len()
        && line.to_lowercase().contains(&short.to_lowercase());
    if label.is_empty() || says_more {
        return format!("{}{dots}", line.trim_end_matches('.'));
    }
    format!("{short}{dots}")
}

/// The single-purpose tools DForm stands in for on the tool bar (Jason,
/// 2026-12-31): looking for one finds DForm.
const DFORM_DOES: &str = "bend taper twist bulge";

/// Edge Chamfer has no button any more (the maintainer, 2027-01-02): looking
/// for it finds Edge Bevel.
const EDGE_BEVEL_DOES: &str = "edge chamfer";

/// What else finds a command: its other names, and what it stands in for.
fn other_words(entry: &operandi_core::command_registry::Entry) -> String {
    let mut words = entry.aliases.join(" ");
    if entry.name == operandi_core::Tool::BendBox.label() {
        words.push(' ');
        words.push_str(DFORM_DOES);
    }
    if entry.name == operandi_core::Tool::EdgeBevel.label() {
        words.push(' ');
        words.push_str(EDGE_BEVEL_DOES);
    }
    words
}

/// The list as it is being gathered.
#[derive(Default)]
pub(super) struct Gather {
    pub rows: Vec<CommandRow>,
    seen: std::collections::HashSet<String>,
}

impl Gather {
    /// Adds `row` unless its command is listed already. A kit may give only
    /// one of a command's buttons its picture; the row wears that one.
    pub(super) fn add(&mut self, row: CommandRow) {
        let command = identity(&row.line);
        if self.seen.insert(command.clone()) {
            self.rows.push(row);
        } else if row.picture.is_some()
            && let Some(listed) = self.rows.iter_mut().find(|r| identity(&r.line) == command)
            && listed.icon.is_none()
        {
            listed.picture = listed.picture.take().or(row.picture);
        }
    }
}

impl Operandi {
    /// Every command Find lists, tool bar first.
    pub(super) fn find_commands(&self) -> Vec<CommandRow> {
        let mut out = Gather::default();
        let ids = self.forms.ids();
        let others = |start: &str| -> Vec<&str> {
            ids.iter()
                .copied()
                .filter(|id| id.starts_with(start) && !TABS.contains(id))
                .filter(|id| !NOT_LISTED.iter().any(|no| id.starts_with(no)))
                .collect()
        };
        let toolbars = others("toolbox.");
        let menus = others("menu.");
        for id in TABS.into_iter().chain(toolbars).chain(menus) {
            if let Some(form) = self.forms.get(id) {
                self.gather_form(&mut out, form, form, 0);
            }
        }
        self.gather_falloffs(&mut out);
        self.gather_kits(&mut out);
        self.gather_lists(&mut out);
        out.rows
    }

    /// The name and line of every command listed.
    #[cfg(test)]
    pub(crate) fn find_lines(&self) -> Vec<(String, String)> {
        let rows = self.find_commands().into_iter().filter(|r| !r.window);
        rows.map(|r| (r.name, r.line)).collect()
    }

    /// The commands of `form` and the forms written inside it. Forms it
    /// names by id come on their own turn.
    pub(super) fn gather_form(&self, out: &mut Gather, outer: &Form, form: &Form, depth: usize) {
        if depth >= MAX_DEPTH {
            return;
        }
        for control in &form.controls {
            if let Some(FormRef::Inline(inner)) = &control.form {
                self.gather_form(out, outer, inner, depth + 1);
            }
            let Some(line) = control.command.as_deref().map(str::trim) else {
                continue;
            };
            let lower = line.to_lowercase();
            let left_out = lower == super::ACTION.to_lowercase()
                || LEFT_OUT.iter().any(|no| lower.starts_with(no));
            if left_out || self.line_state(line).is_none() {
                continue;
            }
            out.add(self.command_row(outer, control, line));
        }
    }

    fn command_row(&self, form: &Form, control: &Control, line: &str) -> CommandRow {
        let label = if control.label.contains('{') {
            self.fill_title(&control.label, line, self.line_state(line).as_ref())
        } else {
            control.label.clone()
        };
        let tool = tool_info::by_name(&line.to_lowercase());
        let takes = tool.map(|t| t.card().takes);
        let entry = operandi_core::command_registry::find_line(line).map(|(e, _)| e);
        let modes = match takes {
            Some(Takes::Points) => Modes::only(Mode::Vertex),
            Some(Takes::Edges) => Modes::only(Mode::Edge),
            Some(Takes::Polygons | Takes::PolygonModeOnly) => Modes::only(Mode::Polygon),
            _ => [Some(line), entry.map(|e| e.name)]
                .into_iter()
                .flatten()
                .find_map(Modes::of_action)
                .unwrap_or(Modes::EVERY),
        };
        CommandRow {
            name: full_name(&label, line),
            place: if form.label.is_empty() {
                String::new()
            } else {
                self.fill_title(&form.label, "", None)
            },
            also: entry.map_or_else(String::new, other_words),
            line: line.to_owned(),
            keys: control.shortcut.clone().unwrap_or_else(|| line.to_owned()),
            icon: crate::toolbox_form::control_icon(control, line).or_else(|| {
                let slug = control.compact_icon.as_deref()?;
                Icon::from_slug(slug)
            }),
            picture: self.control_picture_file(control),
            modes,
            tab_mode: tab_mode(&form.id),
            starts_tool: tool.is_some(),
            infers: matches!(takes, Some(Takes::Points | Takes::Edges)),
            window: false,
        }
    }
}
