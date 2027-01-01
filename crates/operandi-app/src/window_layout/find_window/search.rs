//! Matching and ranking. Every typed word must be in the name (or, for a
//! command, its tab or an older name; for an item, its type). A word at the start of the
//! name counts most, then one at the start of a word inside it.
use crate::icons::Icon;
use crate::materials::shading_panel::{ShaderKey, type_icon};
use operandi_core::Scene;
use operandi_core::shader_tree::{NodeId, NodeKind, TagMask, TextureSource};
use operandi_core::statistics::{self, Row};
use std::collections::HashMap;

/// A word at the very start, at the start of a later word, in the middle
/// of one, or only in the tab's or an older name: lower is better.
const AT_START: usize = 0;
const AT_WORD: usize = 1;
const INSIDE: usize = 3;
const IN_PLACE_NAME: usize = 5;

/// The typed text as lower-case words.
pub(super) fn words(text: &str) -> Vec<String> {
    text.to_lowercase()
        .split_whitespace()
        .map(str::to_owned)
        .collect()
}

/// How well a match at byte `at` of `text` counts.
fn rank(text: &str, at: usize) -> usize {
    match text.as_bytes()[..at].last() {
        None => AT_START,
        Some(b) if b.is_ascii_alphanumeric() => INSIDE,
        Some(_) => AT_WORD,
    }
}

/// A command's score for `words`, lower first; `None` when it doesn't
/// match. `place` is its tab and `also` its other names: one of those whole
/// counts as a word inside the name, so a renamed tool isn't buried. A
/// shorter name wins a tie.
pub(super) fn command_score(
    name: &str,
    place: &str,
    also: &str,
    words: &[String],
) -> Option<(usize, usize)> {
    let (name, place, also) = (
        name.to_lowercase(),
        place.to_lowercase(),
        also.to_lowercase(),
    );
    let mut score = 0;
    for word in words {
        score += match name.find(word.as_str()) {
            Some(at) => rank(&name, at),
            None if also.split_whitespace().any(|other| other == word) => AT_WORD,
            None if place.contains(word.as_str()) || also.contains(word.as_str()) => IN_PLACE_NAME,
            None => return None,
        };
    }
    Some((score, name.len()))
}

/// Up to `max` of `all` (each its name and what else it can be found by,
/// lower case) that match, best first and in list order within a score,
/// and how many match in all.
pub(super) fn best<'a>(
    all: impl Iterator<Item = (&'a str, &'a str)>,
    words: &[String],
    max: usize,
) -> (usize, Vec<usize>) {
    let mut by_score: Vec<Vec<usize>> = vec![Vec::new(); words.len() * IN_PLACE_NAME + 1];
    let mut count = 0;
    'all: for (i, (name, more)) in all.enumerate() {
        let mut score = 0;
        for word in words {
            score += match name.find(word.as_str()) {
                Some(at) => rank(name, at),
                None if more.contains(word.as_str()) => IN_PLACE_NAME,
                None => continue 'all,
            };
        }
        count += 1;
        if by_score[score].len() < max {
            by_score[score].push(i);
        }
    }
    (count, by_score.into_iter().flatten().take(max).collect())
}

/// The parts of `name` the typed words matched, as byte ranges in order.
/// Empty when lower case has other lengths (some non-Latin letters).
pub(super) fn matched(name: &str, words: &[String]) -> Vec<std::ops::Range<usize>> {
    let lower = name.to_lowercase();
    if lower.len() != name.len() {
        return Vec::new();
    }
    let mut found: Vec<_> = words
        .iter()
        .filter_map(|w| lower.find(w.as_str()).map(|at| at..at + w.len()))
        .filter(|r| name.is_char_boundary(r.start) && name.is_char_boundary(r.end))
        .collect();
    found.sort_by_key(|r| r.start);
    let mut out: Vec<std::ops::Range<usize>> = Vec::new();
    for r in found {
        match out.last_mut() {
            Some(last) if r.start <= last.end => last.end = last.end.max(r.end),
            _ => out.push(r),
        }
    }
    out
}

/// A row of the Shader Tree.
pub(super) struct ShaderRow {
    pub key: ShaderKey,
    pub name: String,
    /// Its type and the group it is in ("Image Map in Body Paint"): many
    /// layers share a name.
    pub kind: String,
    pub icon: Icon,
    pub enabled: bool,
    /// The name in lower case, and what else finds it.
    find: (String, String),
}

impl ShaderRow {
    fn new(key: ShaderKey, name: &str, kind: &str, parent: &str, icon: Icon) -> ShaderRow {
        let kind = match parent {
            "" => kind.to_owned(),
            parent => format!("{kind} in {parent}"),
        };
        ShaderRow {
            key,
            name: name.to_owned(),
            icon,
            enabled: true,
            find: (name.to_lowercase(), kind.to_lowercase()),
            kind,
        }
    }

    /// Also found by `text`, which the row doesn't show.
    fn also(mut self, text: Option<&str>) -> ShaderRow {
        if let Some(text) = text {
            self.find.1.push(' ');
            self.find.1.push_str(&text.to_lowercase());
        }
        self
    }

    fn enabled(mut self, enabled: bool) -> ShaderRow {
        self.enabled = enabled;
        self
    }

    pub(super) fn find(&self) -> (&str, &str) {
        (&self.find.0, &self.find.1)
    }
}

/// A selection set, part or vertex map of one mesh.
pub(super) struct NamedRow {
    pub item: u64,
    pub row: statistics::Row,
    /// What it is and the mesh it is on ("Edge Set in Wheel").
    pub kind: String,
    /// The name in lower case, and what else finds it.
    find: (String, String),
    /// How much of `find.1` says what it is; the mesh's name follows.
    what: usize,
}

impl NamedRow {
    /// What `words` are matched with. The mesh's name narrows the rows down
    /// but finds none by itself: "wheel" means the Wheel, not all its maps.
    pub(super) fn find(&self, words: &[String]) -> (&str, &str) {
        let (name, kind) = (&self.find.0, &self.find.1);
        let what = &kind[..self.what];
        let own = |w: &String| name.contains(w.as_str()) || what.contains(w.as_str());
        if words.iter().any(own) {
            (name, kind)
        } else {
            ("", "")
        }
    }
}

/// Every set, part and map of the scene's meshes. The selected meshes come
/// first: many meshes have a map called "Texture", and theirs is meant.
fn named_rows(scene: &Scene) -> Vec<NamedRow> {
    let active = scene.active_meshes();
    let meshes = || scene.items.iter().filter(|i| i.is_mesh());
    let (first, rest): (Vec<_>, Vec<_>) = meshes().partition(|i| active.contains(&i.id));
    let mut rows = Vec::new();
    for item in first.into_iter().chain(rest) {
        for row in statistics::named_rows(&item.mesh) {
            let what: String = match &row {
                Row::VertexSet(_) => "Vertex Set".into(),
                Row::EdgeSet(_) => "Edge Set".into(),
                Row::PolygonSet(_) => "Polygon Set".into(),
                Row::Part(_) => "Part".into(),
                Row::VertexMap(kind, _) => format!("{} Map", kind.label()),
                _ => continue,
            };
            let kind = format!("{what} in {}", item.name);
            let name = row.name().unwrap_or_default().to_lowercase();
            rows.push(NamedRow {
                item: item.id,
                what: what.len(),
                find: (name, kind.to_lowercase()),
                kind,
                row,
            });
        }
    }
    rows
}

/// The scene's names ready to search. Building it is one pass over the
/// items and the Shader Tree, so it is made when Find opens and again only
/// after an edit.
#[derive(Default)]
pub(super) struct SceneIndex {
    pub revision: Option<u64>,
    /// Item id, and its name and type in lower case.
    pub items: Vec<(u64, String)>,
    pub shader_rows: Vec<ShaderRow>,
    pub named: Vec<NamedRow>,
}

impl SceneIndex {
    pub(super) fn of(scene: &Scene, revision: u64) -> SceneIndex {
        let listed = scene.items.iter().filter(|i| i.in_item_list());
        let items = listed
            .map(|i| {
                let kind = crate::render::item_icons::type_name(i);
                (i.id, format!("{} {kind}", i.name).to_lowercase())
            })
            .collect();
        SceneIndex {
            revision: Some(revision),
            items,
            shader_rows: shader_rows(scene),
            named: named_rows(scene),
        }
    }
}

/// Every named row of the Shader Tree, top to bottom, closed ones too. Its
/// lights are left out: they are items, which Scene lists.
fn shader_rows(scene: &Scene) -> Vec<ShaderRow> {
    let tree = &scene.shader_tree;
    let names: HashMap<NodeId, &str> = tree.nodes.iter().map(|n| (n.id, n.name.as_str())).collect();
    let render = ShaderKey::Section("Render");
    let mut rows = vec![ShaderRow::new(
        render,
        &operandi_core::kit_render::render_item_name(&scene.render.renderer),
        "Render settings",
        "",
        Icon::TreeOutput,
    )];
    rows.extend(tree.rows(&|_| false).into_iter().map(|(n, _)| {
        let parent = match n.parent.and_then(|p| names.get(&p)) {
            Some(parent) => parent,
            None if tree.in_library(n.id) => "the Library",
            None => "",
        };
        // A renamed group is still found by its material's name, and an
        // image layer by its picture's.
        let also = match &n.kind {
            NodeKind::Group(g) => match &g.tag {
                TagMask::Name(tag) => Some(tag.as_str()),
                _ => None,
            },
            NodeKind::Texture(t) => match &t.source {
                TextureSource::ImageMap { image, .. } => image
                    .and_then(|id| scene.image(id))
                    .map(|i| i.name.as_str()),
                _ => None,
            },
            _ => None,
        };
        let key = ShaderKey::Layer(n.id);
        ShaderRow::new(key, &n.name, n.type_label(), parent, type_icon(n))
            .also(also)
            .enabled(n.layer.enable)
    }));
    rows.extend(tree.node_graphs.graphs.iter().map(|g| {
        let (key, icon) = (ShaderKey::Graph(g.id), Icon::TreeNodeMaterial);
        ShaderRow::new(key, &g.material.name, "Node Graph", "", icon)
    }));
    for item in scene.environments() {
        let Some(env) = item.environment.as_ref() else {
            continue;
        };
        let key = ShaderKey::Environment(item.id);
        let row = ShaderRow::new(key, &item.name, "Environment", "", Icon::Environment);
        rows.push(row.enabled(item.visible));
        rows.extend(env.layers.iter().map(|n| {
            let key = ShaderKey::EnvironmentLayer(item.id, n.id);
            ShaderRow::new(key, &n.name, n.type_label(), &item.name, Icon::TreeTexture)
                .enabled(n.layer.enable)
        }));
        rows.push(ShaderRow::new(
            ShaderKey::EnvironmentMaterial(item.id),
            &env.material.name,
            "Environment Material",
            &item.name,
            Icon::TreeMaterial,
        ));
    }
    rows
}
