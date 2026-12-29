//! What Find shows for the typed text: the sections and their rows.
use super::catalog::{CommandRow, Modes};
use super::search::{self, SceneIndex};
use super::{Open, Scope};
use crate::icons::Icon;
use crate::materials::shading_panel::ShaderKey;
use crate::render::item_icons;
use crate::tree_list::RowIcon;
use crate::unavailable::TOOL_ACTIVE;
use crate::*;
use operandi_core::borrowed_selection::Conversion;
use operandi_core::statistics;

/// Rows a section shows on the All tab before "more".
const COMMANDS_SHOWN: usize = 5;
const CONVERTED_SHOWN: usize = 3;
const ITEMS_SHOWN: usize = 6;
const NAMED_SHOWN: usize = 4;
const SHADER_ROWS_SHOWN: usize = 4;
const WINDOWS_SHOWN: usize = 4;
const OTHER_MODES_SHOWN: usize = 4;
/// Rows a section shows on its own tab: more than anyone reads, few enough
/// to lay out every frame.
const TAB_SHOWN: usize = 100;
const ITEMS_TAB_SHOWN: usize = 50;
/// Recent commands offered before anything is typed.
const RECENT_SHOWN: usize = 4;
/// Counting what a selection turns into walks the selection and the mesh
/// once. Above this many elements the header leaves the number out.
const COUNTED: usize = 200_000;

/// The section of the selection sets, parts and vertex maps.
pub(super) const NAMED: &str = "Sets, Parts and Maps";
/// The section of the panels, windows, layouts and files.
pub(super) const WINDOWS: &str = "Panels, Layouts and Files";

/// What a row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Pick {
    /// The command with this number in the catalog.
    Command(usize),
    /// The same, on the selection converted to this mode.
    Convert(usize, Mode),
    Item(u64),
    /// The set, part or map with this number in the scene index.
    Named(usize),
    /// A row of the Shader Tree.
    Shader(ShaderKey),
    /// "12 more in Scene": opens that tab.
    More(Scope),
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub pick: Pick,
    pub name: String,
    /// The tab or type, after the name.
    pub kind: String,
    /// At the right: the key, or Hidden / Locked.
    pub note: String,
    pub icon: RowIcon,
    /// A kit's picture file, drawn instead of `icon`.
    pub picture: Option<String>,
    /// Why it can't be picked now.
    pub why: Option<String>,
}

#[derive(Clone, Debug)]
pub(super) struct Section {
    pub title: String,
    /// What the selection turns into, after a Convert To title.
    pub gives: String,
    pub rows: Vec<Row>,
}

#[derive(Default)]
pub(super) struct Results {
    pub sections: Vec<Section>,
    /// Matching items, of how many.
    pub items: Option<(usize, usize)>,
}

impl Results {
    /// The rows that can be picked, top to bottom.
    pub(super) fn pickable(&self) -> impl Iterator<Item = &Row> {
        self.sections
            .iter()
            .flat_map(|s| &s.rows)
            .filter(|r| r.why.is_none())
    }
}

/// Everything the results depend on.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Basis {
    text: String,
    scope: Scope,
    revision: u64,
    mode: Mode,
    active: Option<u64>,
    selected: usize,
    tool_open: bool,
}

/// "8 edges, the outline": what a Convert To header promises.
pub(super) fn gives(c: &Conversion, from: Mode, target: Mode) -> String {
    if c.selected == 0 {
        return "nothing selected".into();
    }
    let noun = match target {
        Mode::Vertex => "point",
        Mode::Edge => "edge",
        _ => "polygon",
    };
    let count = super::ui::grouped(c.made);
    let s = if c.made == 1 { "" } else { "s" };
    let which = match (from, target, c.every_edge) {
        (Mode::Polygon, Mode::Edge, true) => ", all of them",
        (Mode::Polygon, Mode::Edge, false) => ", the outline",
        _ => "",
    };
    format!("{count} {noun}{s}{which}")
}

/// Why a selection gives nothing.
pub(super) fn gives_nothing(from: Mode, target: Mode) -> String {
    let what = if from == Mode::Vertex {
        "points"
    } else {
        "edges"
    };
    match target {
        Mode::Polygon => format!("The selected {what} don't make a whole polygon"),
        Mode::Edge => "No edge joins the selected points".into(),
        _ => "The selection gives no points".into(),
    }
}

fn mode_title(mode: Mode) -> &'static str {
    match mode {
        Mode::Vertex => "Vertices",
        Mode::Edge => "Edges",
        Mode::Polygon => "Polygons",
        _ => "Items",
    }
}

/// The other component modes, the nearest first.
fn conversions(from: Mode) -> &'static [Mode] {
    match from {
        Mode::Vertex => &[Mode::Edge, Mode::Polygon],
        Mode::Edge => &[Mode::Vertex, Mode::Polygon],
        Mode::Polygon => &[Mode::Edge, Mode::Vertex],
        Mode::Item | Mode::Center | Mode::Pivot => &[],
    }
}

/// One matching command, sorted into its section.
enum Place {
    Here(Option<String>),
    Convert(Mode),
    Elsewhere(String),
}

impl Operandi {
    /// Makes `open`'s results again when something they show changed.
    pub(super) fn refresh_find(&self, open: &mut Open) {
        let selection = &self.editor.scene.selection;
        let basis = Basis {
            text: open.text.clone(),
            scope: open.scope,
            revision: self.editor.revision,
            mode: selection.mode,
            active: selection.item,
            selected: selection.component_count(),
            tool_open: self.editor.require_idle().is_err(),
        };
        if open.made_from.as_ref() == Some(&basis) {
            return;
        }
        let same_text = open
            .made_from
            .as_ref()
            .is_some_and(|b| b.text == basis.text && b.scope == basis.scope);
        if !same_text {
            open.marked = 0;
            open.follow = true;
        }
        if open.index.revision != Some(basis.revision) {
            open.index = SceneIndex::of(&self.editor.scene, basis.revision);
        }
        let words = search::words(&open.text);
        let mut results = Results::default();
        let mut after = None;
        if matches!(open.scope, Scope::All | Scope::Commands) {
            if words.is_empty() {
                self.commands_untyped(open, &mut results);
            } else {
                after = Some(self.matching_commands(open, &words, &mut results));
            }
        }
        let typed = open.scope == Scope::All && !words.is_empty();
        if typed || open.scope == Scope::Scene {
            self.matching_items(open, &words, &mut results);
            self.matching_named(open, &words, &mut results);
        }
        if typed || open.scope == Scope::ShaderTree {
            matching_shader_rows(open, &words, &mut results);
        }
        results.sections.extend(after.into_iter().flatten());
        results.sections.retain(|s| !s.rows.is_empty());
        open.results = results;
        open.marked = open
            .marked
            .min(open.results.pickable().count().saturating_sub(1));
        open.made_from = Some(basis);
    }

    /// Before anything is typed: the recent commands, then the mode's own.
    fn commands_untyped(&self, open: &Open, out: &mut Results) {
        let mode = self.editor.scene.selection.mode;
        let runs = |row: &CommandRow| matches!(self.place(row), Place::Here(None));
        let recent: Vec<usize> = self
            .panel_popovers
            .find
            .recent
            .iter()
            .filter_map(|line| open.commands.iter().position(|c| &c.line == line))
            .filter(|&i| runs(&open.commands[i]))
            .take(RECENT_SHOWN)
            .collect();
        let tab = match mode {
            Mode::Vertex => "Vertex",
            Mode::Edge => "Edge",
            Mode::Polygon => "Polygon",
            _ => "Items",
        };
        let own = (0..open.commands.len()).filter(|i| {
            let row = &open.commands[*i];
            row.place == tab && !recent.contains(i) && runs(row)
        });
        let own: Vec<Row> = own.map(|i| self.command_result(open, i, None)).collect();
        let recent = recent
            .into_iter()
            .map(|i| self.command_result(open, i, None));
        out.sections.push(section("Recent", recent.collect()));
        out.sections.push(section(&format!("{tab} commands"), own));
    }

    /// Commands and Convert To; returns the panels, layouts and files, and
    /// the commands that need another mode, which come after the scene's
    /// sections.
    fn matching_commands(&self, open: &Open, words: &[String], out: &mut Results) -> [Section; 2] {
        let mode = self.editor.scene.selection.mode;
        let recent = &self.panel_popovers.find.recent;
        let mut hits: Vec<_> = open
            .commands
            .iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let (score, len) = search::command_score(&c.name, &c.place, words)?;
                // The mode's own tab a little ahead of the others.
                let score = score + usize::from(c.tab_mode != Some(mode));
                Some((score, !recent.contains(&c.line), len, i))
            })
            .collect();
        hits.sort_unstable();
        let targets = conversions(mode);
        let (mut here, mut greyed, mut elsewhere) = (Vec::new(), Vec::new(), Vec::new());
        let mut windows = Vec::new();
        let mut converted: Vec<Vec<usize>> = vec![Vec::new(); targets.len()];
        for (.., i) in hits {
            if open.commands[i].window {
                windows.push(self.command_result(open, i, None));
                continue;
            }
            match self.place(&open.commands[i]) {
                Place::Here(None) => here.push(self.command_result(open, i, None)),
                Place::Here(why) => greyed.push(self.command_result(open, i, why)),
                Place::Convert(to) => {
                    if let Some(at) = targets.iter().position(|t| *t == to) {
                        converted[at].push(i);
                    }
                }
                Place::Elsewhere(why) => elsewhere.push(self.command_result(open, i, Some(why))),
            }
        }
        here.extend(greyed);
        let all = open.scope == Scope::All;
        let shown = |few| if all { few } else { TAB_SHOWN };
        cut(&mut here, shown(COMMANDS_SHOWN));
        out.sections.push(section("Commands", here));
        for (&to, commands) in targets.iter().zip(converted) {
            if !commands.is_empty() {
                let rows = self.converted_section(open, to, &commands, shown(CONVERTED_SHOWN));
                out.sections.push(rows);
            }
        }
        elsewhere.truncate(shown(OTHER_MODES_SHOWN));
        cut(&mut windows, shown(WINDOWS_SHOWN));
        [
            section(WINDOWS, windows),
            section("Commands in other modes", elsewhere),
        ]
    }

    fn converted_section(&self, open: &Open, to: Mode, commands: &[usize], max: usize) -> Section {
        let from = self.editor.scene.selection.mode;
        let made = (self.editor.scene.selection.component_count() <= COUNTED)
            .then(|| self.editor.conversion_to(to));
        let nothing = made
            .filter(|c| c.selected > 0 && c.made == 0)
            .map(|_| gives_nothing(from, to));
        let mut rows: Vec<Row> = commands
            .iter()
            .map(|&i| {
                let ready = self.converts_now(&open.commands[i], to);
                let busy = (!ready).then(|| TOOL_ACTIVE.to_owned());
                let mut row = self.command_result(open, i, nothing.clone().or(busy));
                row.pick = Pick::Convert(i, to);
                // Its key works in its own mode, not here.
                row.note.clear();
                row
            })
            .collect();
        rows.sort_by_key(|r| r.why.is_some());
        cut(&mut rows, max);
        Section {
            title: format!("Convert To {}", mode_title(to)),
            gives: match (&nothing, made) {
                (None, Some(c)) => gives(&c, from, to),
                _ => String::new(),
            },
            rows,
        }
    }

    /// Whether a Convert To row can run with what is open now. A borrowed
    /// selection needs every tool closed; Convert to Polygons doesn't
    /// (UIC-307), and a tool started after it replaces the open one.
    fn converts_now(&self, command: &CommandRow, to: Mode) -> bool {
        let convert_runs = || {
            let state = self.line_state(super::run::TO_POLYGONS);
            state.is_some_and(|s| s.unavailable.is_none())
        };
        command.infers
            || self.editor.require_idle().is_ok()
            || (to == Mode::Polygon && command.starts_tool && convert_runs())
    }

    /// Where a command goes in the current mode.
    fn place(&self, row: &CommandRow) -> Place {
        let mode = self.editor.scene.selection.mode;
        let why = |row: &CommandRow| self.line_state(&row.line).and_then(|s| s.unavailable);
        let needed = if row.modes.has(mode) {
            let why = why(row);
            match row.tab_mode {
                // Its button says it can't run here, and it is another
                // mode's: that mode is what it needs.
                Some(tab) if why.is_some() && tab != mode => Modes::only(tab),
                _ => return Place::Here(why),
            }
        } else {
            row.modes
        };
        if let Some(&to) = conversions(mode).iter().find(|&&m| needed.has(m)) {
            return Place::Convert(to);
        }
        let names: Vec<&str> = Modes::LISTED
            .into_iter()
            .filter(|&m| needed.has(m))
            .map(mode_title)
            .collect();
        Place::Elsewhere(format!("Switch to {} mode first", names.join(" or ")))
    }

    fn command_result(&self, open: &Open, i: usize, why: Option<String>) -> Row {
        let c = &open.commands[i];
        let key = self.shortcut_binding(&c.keys);
        Row {
            pick: Pick::Command(i),
            name: c.name.clone(),
            kind: c.place.clone(),
            note: key.map(|k| input::display_chord(k)).unwrap_or_default(),
            icon: c.icon.map_or(RowIcon::None, RowIcon::Icon),
            picture: c.picture.clone(),
            why,
        }
    }

    fn matching_items(&self, open: &Open, words: &[String], out: &mut Results) {
        let tab = open.scope == Scope::Scene;
        let items = &open.index.items;
        let max = if tab { ITEMS_TAB_SHOWN } else { ITEMS_SHOWN };
        let (count, found) = search::best(items.iter().map(|(_, t)| (t.as_str(), "")), words, max);
        let scene = &self.editor.scene;
        let mut rows: Vec<Row> = found
            .into_iter()
            .filter_map(|i| scene.item(items[i].0))
            .map(|item| Row {
                pick: Pick::Item(item.id),
                name: item.name.clone(),
                kind: item_icons::type_name(item).into(),
                note: self.item_note(item.id),
                icon: item_icons::row_icon(item),
                picture: None,
                why: None,
            })
            .collect();
        if !tab && count > rows.len() {
            rows.push(more(count - rows.len(), Scope::Scene));
        }
        out.items = Some((count, items.len()));
        out.sections.push(section("Scene", rows));
    }

    /// Selection sets, parts and vertex maps. The Scene tab lists them only
    /// once something is typed: until then it is the scene's items.
    fn matching_named(&self, open: &Open, words: &[String], out: &mut Results) {
        if words.is_empty() {
            return;
        }
        let tab = open.scope == Scope::Scene;
        let all = &open.index.named;
        let max = if tab { ITEMS_TAB_SHOWN } else { NAMED_SHOWN };
        let (count, found) = search::best(all.iter().map(|r| r.find(words)), words, max);
        let mut rows: Vec<Row> = found
            .into_iter()
            .map(|i| Row {
                pick: Pick::Named(i),
                name: all[i].row.name().unwrap_or_default().to_owned(),
                kind: all[i].kind.clone(),
                note: self.item_note(all[i].item),
                icon: RowIcon::Icon(match all[i].row {
                    statistics::Row::Part(_) => Icon::TagPart,
                    statistics::Row::VertexMap(..) => Icon::TreeUvMap,
                    _ => Icon::TagSelectionSet,
                }),
                picture: None,
                why: None,
            })
            .collect();
        if !tab && count > rows.len() {
            rows.push(more(count - rows.len(), Scope::Scene));
        }
        out.sections.push(section(NAMED, rows));
    }

    /// Hidden or Locked, for the item a row is or sits on.
    fn item_note(&self, id: u64) -> String {
        let item = self.editor.scene.item(id);
        match item.map(|i| (i.visible, i.is_locked())) {
            Some((false, _)) => "Hidden".into(),
            Some((true, true)) => "Locked".into(),
            _ => String::new(),
        }
    }
}

fn matching_shader_rows(open: &Open, words: &[String], out: &mut Results) {
    let tab = open.scope == Scope::ShaderTree;
    let all = &open.index.shader_rows;
    let max = if tab { TAB_SHOWN } else { SHADER_ROWS_SHOWN };
    let (count, found) = search::best(all.iter().map(|r| r.find()), words, max);
    let mut rows: Vec<Row> = found
        .into_iter()
        .map(|i| Row {
            pick: Pick::Shader(all[i].key),
            name: all[i].name.clone(),
            kind: all[i].kind.clone(),
            note: if all[i].enabled { "" } else { "Off" }.into(),
            icon: RowIcon::Icon(all[i].icon),
            picture: None,
            why: None,
        })
        .collect();
    if !tab && count > rows.len() {
        rows.push(more(count - rows.len(), Scope::ShaderTree));
    }
    out.sections.push(section("Shader Tree", rows));
}

fn section(title: &str, rows: Vec<Row>) -> Section {
    Section {
        title: title.into(),
        gives: String::new(),
        rows,
    }
}

/// Keeps `max` rows and says how many more the Commands tab has.
fn cut(rows: &mut Vec<Row>, max: usize) {
    if rows.len() > max {
        let left = rows.len() - max;
        rows.truncate(max);
        rows.push(more(left, Scope::Commands));
    }
}

fn more(count: usize, scope: Scope) -> Row {
    Row {
        pick: Pick::More(scope),
        name: format!("{} more in {}", super::ui::grouped(count), scope.label()),
        kind: String::new(),
        note: String::new(),
        icon: RowIcon::None,
        picture: None,
        why: None,
    }
}
