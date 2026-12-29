//! What a kit's command needs before it can run (`needs` on `[[command]]`
//! and `[[python.command]]`, kit platform design 2.5). The host checks it
//! from the scene alone, so a button greys without asking the kit (UIC-223).
use crate::item_query;
use crate::selection_query::mode_name;
use crate::{Item, Mode, Result, Scene};
use serde::Deserialize;

/// `needs = { modes = ["edge"], selection = 1, item_kinds = ["mesh"] }`.
/// Each part left out asks for nothing.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Needs {
    /// It runs in one of these selection modes.
    pub modes: Vec<String>,
    /// The least that must be selected: vertices, edges or polygons in
    /// their modes, else items (those of `item_kinds`, when it names any).
    pub selection: usize,
    /// At least one selected item is of one of these kinds: a word of
    /// `operandi.item.list`, or a kit's own kind (`splat.cloud`).
    pub item_kinds: Vec<String>,
}

const MODES: [Mode; 6] = [
    Mode::Vertex,
    Mode::Edge,
    Mode::Polygon,
    Mode::Item,
    Mode::Center,
    Mode::Pivot,
];

impl Needs {
    /// Refuses a mode or a kind that doesn't exist: the command would stay
    /// grey for good.
    pub fn check(&self, command: &str) -> Result<()> {
        let modes = MODES.map(mode_name);
        if let Some(mode) = self.modes.iter().find(|m| !modes.contains(&m.as_str())) {
            return Err(format!(
                "Command {command}: needs has no mode \"{mode}\"; use {}",
                modes.join(", ")
            ));
        }
        let known = |k: &String| k.contains('.') || item_query::KINDS.contains(&k.as_str());
        if let Some(kind) = self.item_kinds.iter().find(|k| !known(k)) {
            return Err(format!(
                "Command {command}: needs has no item kind \"{kind}\"; use {}, or a kit's own (kit.kind)",
                item_query::KINDS.join(", ")
            ));
        }
        Ok(())
    }

    /// Why the command can't run on `scene` now; `None` when it can.
    pub fn unmet(&self, scene: &Scene) -> Option<String> {
        if *self == Self::default() {
            return None;
        }
        let mode = scene.selection.mode;
        if !self.modes.is_empty() && !self.modes.iter().any(|m| m == mode_name(mode)) {
            return Some(format!("Needs {} mode", list(&self.modes, capitalized)));
        }
        if !self.item_kinds.is_empty() || mode.is_item_selection() {
            let least = match (mode.is_item_selection(), self.item_kinds.is_empty()) {
                (true, true) => self.selection,
                (true, false) => self.selection.max(1),
                (false, _) => 1,
            };
            let items = scene.selected_items().into_iter();
            let fitting = items
                .filter_map(|id| scene.item(id))
                .filter(|item| self.takes(item))
                .take(least)
                .count();
            if fitting < least {
                let what = match self.item_kinds.is_empty() {
                    true => "item".to_owned(),
                    false => format!("{} item", list(&self.item_kinds, spoken_kind)),
                };
                return Some(select_first(least, &what));
            }
        }
        if !mode.is_item_selection() && selected_components(scene) < self.selection {
            return Some(select_first(self.selection, mode_name(mode)));
        }
        None
    }

    fn takes(&self, item: &Item) -> bool {
        let own = item.kit.as_ref().map(|kit| kit.kind.as_str());
        self.item_kinds.is_empty()
            || self
                .item_kinds
                .iter()
                .any(|kind| kind == item_query::kind(item) || Some(kind.as_str()) == own)
    }
}

/// The current mode's selected components: on every active mesh, or on a
/// Mesh Stack's result.
fn selected_components(scene: &Scene) -> usize {
    let selection = &scene.selection;
    let on_stack = selection
        .on_stack
        .as_deref()
        .map_or(0, |on| match selection.mode {
            Mode::Vertex => on.vertices.len(),
            Mode::Edge => on.edges.len(),
            Mode::Polygon => on.faces.len(),
            Mode::Item | Mode::Center | Mode::Pivot => 0,
        });
    selection.component_count().max(on_stack)
}

fn select_first(least: usize, what: &str) -> String {
    match (least, what) {
        (1, what) => {
            let article = if what.starts_with(['a', 'e', 'i', 'o', 'u']) {
                "an"
            } else {
                "a"
            };
            format!("Select {article} {what} first")
        }
        (_, "vertex") => format!("Select at least {least} vertices first"),
        _ => format!("Select at least {least} {what}s first"),
    }
}

/// "A", "A or B", "A, B or C".
fn list(words: &[String], say: fn(&str) -> String) -> String {
    let words: Vec<String> = words.iter().map(|word| say(word)).collect();
    match words.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} or {last}", rest.join(", ")),
        _ => words.concat(),
    }
}

fn capitalized(word: &str) -> String {
    let mut chars = word.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// `groupLocator` and `texture_locator` as people say them.
fn spoken_kind(kind: &str) -> String {
    if kind.contains('.') {
        return kind.to_owned();
    }
    let mut out = String::with_capacity(kind.len() + 1);
    for c in kind.chars() {
        match c {
            '_' => out.push(' '),
            c if c.is_ascii_uppercase() => {
                out.push(' ');
                out.push(c.to_ascii_lowercase());
            }
            c => out.push(c),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Editor;

    fn needs(toml: &str) -> Needs {
        toml::from_str(toml).unwrap()
    }

    #[test]
    fn a_command_says_what_is_missing() {
        let mut e = Editor::default();
        crate::command_line::run_line(&mut e, "mesh.new")
            .unwrap()
            .unwrap();
        let id = e.scene.selection.item.unwrap();
        let why = |e: &Editor, toml: &str| needs(toml).unmet(&e.scene);

        assert_eq!(why(&e, ""), None);
        e.scene.selection.mode = Mode::Item;
        assert_eq!(
            why(&e, "modes = ['edge', 'polygon']").unwrap(),
            "Needs Edge or Polygon mode"
        );
        assert_eq!(why(&e, "selection = 1\nitem_kinds = ['mesh']"), None);
        assert_eq!(
            why(&e, "selection = 2").unwrap(),
            "Select at least 2 items first"
        );
        assert_eq!(
            why(&e, "item_kinds = ['camera', 'groupLocator']").unwrap(),
            "Select a camera or group locator item first"
        );

        e.scene.selection.mode = Mode::Edge;
        let edge = "modes = ['edge']\nselection = 1\nitem_kinds = ['mesh']";
        assert_eq!(why(&e, edge).unwrap(), "Select an edge first");
        e.scene.selection.edges = vec![(0, 1)].into();
        assert_eq!(why(&e, edge), None);
        // Another mode's selection doesn't count.
        e.scene.selection.mode = Mode::Vertex;
        assert_eq!(
            why(&e, "selection = 3").unwrap(),
            "Select at least 3 vertices first"
        );
        assert_eq!(e.scene.selection.item, Some(id));
        e.scene.selection.item = None;
        e.scene.selection.mode = Mode::Item;
        assert_eq!(why(&e, "selection = 1").unwrap(), "Select an item first");
    }

    #[test]
    fn a_misspelled_need_is_refused() {
        assert_eq!(needs("modes = ['pivot']").check("a.b"), Ok(()));
        assert_eq!(needs("item_kinds = ['splat.cloud']").check("a.b"), Ok(()));
        let mode = needs("modes = ['edges']").check("a.b").unwrap_err();
        assert!(mode.contains("no mode \"edges\""), "{mode}");
        let kind = needs("item_kinds = ['Mesh']").check("a.b").unwrap_err();
        assert!(kind.contains("no item kind \"Mesh\""), "{kind}");
        assert!(toml::from_str::<Needs>("mode = 'edge'").is_err());
    }
}
