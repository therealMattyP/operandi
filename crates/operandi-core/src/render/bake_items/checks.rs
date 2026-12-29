//! What is wrong with a bake item, said before it bakes. Kept apart from
//! the baking itself: these are only messages, and changing them changes no
//! picture.
use super::files::bake_files;
use super::textures::{TextureBake, TextureMap};
use super::{BakeItem, BakeKind, BakePlan};
use crate::shader_tree::NodeId;
use crate::{Item, Scene};

/// One thing wrong with a bake item.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BakeProblem {
    /// The bake would come out empty or lose a picture, so it doesn't
    /// start. Otherwise it bakes, without the part named here.
    pub stops: bool,
    /// It is only that the item's folder isn't there; making it is enough.
    pub needs_folder: bool,
    pub text: String,
}

fn stop(text: impl Into<String>) -> BakeProblem {
    BakeProblem {
        stops: true,
        needs_folder: false,
        text: text.into(),
    }
}

fn warn(text: impl Into<String>) -> BakeProblem {
    BakeProblem {
        stops: false,
        needs_folder: false,
        text: text.into(),
    }
}

/// Everything wrong with `item` in `scene` (the evaluated one), the most
/// basic first.
pub fn bake_problems(scene: &Scene, item: &BakeItem) -> Vec<BakeProblem> {
    if item.kind == BakeKind::Textures {
        return textures_problems(scene, item);
    }
    if item.uv_map.is_empty() {
        return vec![stop("Pick the UV map to bake into")];
    }
    let mut found = tile_problems(item);
    found.extend(target_problems(scene, item));
    found.extend(source_problems(scene, item));
    found.extend(output_problems(scene, item));
    // Without pictures there are no files to look at.
    if item.save && !found.iter().any(|p| p.stops) {
        found.extend(file_problems(scene, item));
    }
    found
}

/// Everything wrong with a texture bake item. A texture that can't be baked
/// is left out as long as another one can; what is wrong with all of them
/// alike is said once.
fn textures_problems(scene: &Scene, item: &BakeItem) -> Vec<BakeProblem> {
    let mut found: Vec<(BakeProblem, Vec<NodeId>)> = Vec::new();
    for &layer in &item.textures {
        for problem in texture_problems(scene, item, layer) {
            match found.iter_mut().find(|(p, _)| *p == problem) {
                Some((_, layers)) => layers.push(layer),
                None => found.push((problem, vec![layer])),
            }
        }
    }
    let stopped = |layer: &NodeId| found.iter().any(|(p, on)| p.stops && on.contains(layer));
    if item.textures.iter().all(stopped) {
        // Also with an empty list.
        let none = item.textures.is_empty();
        let empty = none.then(|| stop("Pick the textures to bake into"));
        let named = found.iter().map(|(p, on)| named(scene, item, p, on));
        return empty.into_iter().chain(named).collect();
    }
    let left_out = |(p, on): &(BakeProblem, Vec<NodeId>)| {
        let p = named(scene, item, p, on);
        match p.stops {
            true => warn(format!("{}, left out", p.text)),
            false => p,
        }
    };
    found.iter().map(left_out).collect()
}

/// `problem` with the names of the textures it is `on`, unless that is all
/// of them.
fn named(scene: &Scene, item: &BakeItem, problem: &BakeProblem, on: &[NodeId]) -> BakeProblem {
    if on.len() == item.textures.len() {
        return problem.clone();
    }
    let name = |&id: &NodeId| scene.shader_tree.get(id).map_or("", |n| n.name.as_str());
    let names: Vec<&str> = on.iter().map(name).filter(|n| !n.is_empty()).collect();
    let text = match names.is_empty() {
        true => problem.text.clone(),
        false => format!("{}: {}", names.join(", "), problem.text),
    };
    BakeProblem {
        text,
        ..problem.clone()
    }
}

/// What is wrong with `item`'s bake into image layer `layer`.
pub fn texture_problems(scene: &Scene, item: &BakeItem, layer: NodeId) -> Vec<BakeProblem> {
    let bake = match TextureBake::new(scene, item, layer) {
        Ok(bake) => bake,
        Err(why) => return vec![stop(why)],
    };
    let mut found = target_problems(scene, &bake.item);
    let by_distance = item.distance > 0.0 && item.cage.is_empty();
    if bake.map == TextureMap::Displacement && item.from_source && !by_distance {
        found.push(stop(
            "A displacement bake from a source needs a Distance and no Cage",
        ));
    } else {
        found.extend(source_problems(scene, &bake.item));
    }
    if !bake.shows_in_place(scene) {
        found.push(warn(
            "Its Texture Locator doesn't show the image straight on the UV map, so the bake won't line up",
        ));
    }
    found
}

/// "Cube", "Cube and Ball" or "Cube and 3 others".
fn names(items: &[&Item]) -> String {
    match items {
        [] => String::new(),
        [one] => one.name.clone(),
        [one, two] => format!("{} and {}", one.name, two.name),
        [one, rest @ ..] => format!("{} and {} others", one.name, rest.len()),
    }
}

fn tile_problems(item: &BakeItem) -> Vec<BakeProblem> {
    match item.udim && item.udim_start > item.udim_end {
        true => vec![stop("The first UDIM tile is after the last one")],
        false => Vec::new(),
    }
}

/// Splits `items` by `wanted`, and says what that leaves: nothing at all
/// stops the bake with `none`, some missing is `some` with their names.
fn missing(
    items: Vec<&Item>,
    wanted: impl Fn(&Item) -> bool,
    none: impl FnOnce(&str) -> String,
    some: impl FnOnce(&str) -> String,
) -> (Vec<&Item>, Option<BakeProblem>) {
    let (kept, left): (Vec<_>, Vec<_>) = items.into_iter().partition(|i| wanted(i));
    let problem = match (kept.is_empty(), left.is_empty()) {
        (_, true) => None,
        (true, false) => Some(stop(none(&names(&left)))),
        (false, false) => Some(warn(some(&names(&left)))),
    };
    (kept, problem)
}

fn target_problems(scene: &Scene, item: &BakeItem) -> Vec<BakeProblem> {
    let map = &item.uv_map;
    let targets = item.target_meshes(scene);
    if targets.is_empty() {
        return vec![stop(match item.targets.is_empty() {
            true => format!("No mesh has a UV map named {map}"),
            false => "The target meshes are gone or have no polygons".into(),
        })];
    }
    let (targets, no_map) = missing(
        targets,
        |i| i.mesh.uv_maps.contains_key(map),
        |names| format!("No UV map named {map} on {names}"),
        |names| format!("No UV map named {map} on {names}, left out"),
    );
    let (targets, hidden) = missing(
        targets,
        |i| item.hidden_targets || scene.shows(i),
        |names| format!("Hidden: {names}. Show it, or turn on Bake Hidden Targets"),
        |names| format!("Hidden, left out: {names}"),
    );
    let mut found: Vec<BakeProblem> = no_map.into_iter().chain(hidden).collect();
    if !targets.is_empty() && !targets.iter().any(|i| any_uv_in_tiles(i, item)) {
        found.push(stop(match (item.kind, item.udim) {
            (BakeKind::Textures, _) => format!("No UVs of {map} are in the 0-1 square"),
            (_, true) => format!("No UVs of {map} are in the UDIM tiles"),
            (_, false) => {
                format!("No UVs of {map} are in the 0-1 square; turn on UDIM for other tiles")
            }
        }));
    }
    let no_cage = |i: &&Item| !i.mesh.attributes.relative_morphs.contains_key(&item.cage);
    let without: Vec<&Item> = targets.into_iter().filter(no_cage).collect();
    if item.from_source && !item.cage.is_empty() && !without.is_empty() {
        let text = format!(
            "No morph map named {} (the cage) on {}",
            item.cage,
            names(&without)
        );
        found.push(match item.distance > 0.0 {
            true => warn(format!("{text}: Distance is used there")),
            false => stop(text),
        });
    }
    found
}

/// Whether a polygon of `target` touches a tile that gets a picture.
fn any_uv_in_tiles(target: &Item, item: &BakeItem) -> bool {
    /// UDIM rows are ten tiles wide.
    const TILES_ACROSS: i64 = 10;
    let first = i64::from(super::FIRST_TILE);
    let tiles = i64::from(*item.tiles().start())..=i64::from(*item.tiles().end());
    let Some(map) = target.mesh.uv_maps.get(&item.uv_map) else {
        return false;
    };
    map.iter().any(|polygon| {
        let mut corners = polygon.iter().flatten();
        let Some(&start) = corners.next() else {
            return false;
        };
        let (lo, hi) = corners.fold((start, start), |(lo, hi), &c| (lo.min(c), hi.max(c)));
        // A polygon that only touches a tile's edge is not in it.
        let (lo, hi) = (lo.floor().as_i64vec2(), hi.ceil().as_i64vec2());
        let columns = lo.x.max(0)..hi.x.min(TILES_ACROSS);
        let in_row = |v: i64| {
            let mut tiles_there = columns.clone().map(|u| first + u + TILES_ACROSS * v);
            tiles_there.any(|t| tiles.contains(&t))
        };
        let last_row = (*tiles.end() - first) / TILES_ACROSS + 1;
        (lo.y.max(0)..hi.y.min(last_row)).any(in_row)
    })
}

fn source_problems(scene: &Scene, item: &BakeItem) -> Vec<BakeProblem> {
    if !item.from_source {
        return Vec::new();
    }
    if !item.looks_at_sources() {
        return vec![warn(
            "Bake from Source has no Distance and no cage, so the targets' own look is baked",
        )];
    }
    let sources = item.source_meshes(scene);
    if sources.is_empty() {
        return vec![stop(match item.sources.is_empty() {
            true => format!(
                "No mesh to bake from: every one has the UV map {}",
                item.uv_map
            ),
            false => "The source meshes are gone or have no polygons".into(),
        })];
    }
    let shown = |i: &Item| item.hidden_sources || scene.shows(i);
    if item.sources.is_empty() && sources.iter().any(|i| shown(i)) {
        // Meshes nobody listed may well be hidden on purpose.
        return Vec::new();
    }
    let (_, hidden) = missing(
        sources,
        shown,
        |names| format!("Hidden: {names}. Show it, or turn on Bake Hidden Sources"),
        |names| format!("Hidden, left out: {names}"),
    );
    hidden.into_iter().collect()
}

fn output_problems(scene: &Scene, item: &BakeItem) -> Vec<BakeProblem> {
    let baked = BakePlan::new(scene, item).outputs;
    if baked.is_empty() {
        return vec![stop(match item.outputs.is_empty() {
            true => "No Render Output is enabled",
            false => {
                "The render outputs are switched off or gone; turn on Bake Hidden Outputs to bake switched off ones"
            }
        })];
    }
    let off: Vec<&str> = (item.outputs.iter())
        .filter_map(|&id| scene.shader_tree.get(id))
        .filter(|n| !n.layer.enable && !item.hidden_outputs)
        .map(|n| n.name.as_str())
        .collect();
    match off.is_empty() {
        true => Vec::new(),
        false => vec![warn(format!("Switched off, left out: {}", off.join(", ")))],
    }
}

fn file_problems(scene: &Scene, item: &BakeItem) -> Vec<BakeProblem> {
    let mut found = Vec::new();
    if item.folder.is_empty() {
        found.push(stop("Pick the folder to save in"));
    } else if item.missing_folder().is_some() {
        found.push(BakeProblem {
            needs_folder: true,
            ..stop(format!("There is no folder {}", item.folder))
        });
    }
    let outputs = BakePlan::new(scene, item).outputs;
    let names: Vec<&str> = outputs.iter().map(|o| o.name.as_str()).collect();
    let mut files = bake_files(scene, item, &names, *item.tiles().start());
    let nameless = |f: &std::path::PathBuf| {
        let name = f.file_name().unwrap_or_default().to_string_lossy();
        name.starts_with('.')
    };
    if item.pattern.is_empty() || files.iter().any(nameless) {
        found.push(stop("Type a file name"));
        return found;
    }
    // Two disks out of three don't tell capitals apart.
    files.iter_mut().for_each(|f| {
        *f = f.to_string_lossy().to_lowercase().into();
    });
    files.sort();
    if files.windows(2).any(|w| w[0] == w[1]) {
        found.push(stop(
            "Several outputs would save to the same file; put <output> in the file name",
        ));
    }
    found
}
