//! Kit materials as the Shader Tree's Add Layer menu lists them: one
//! sub-menu per turned-on kit, its materials first, then its node kinds
//! (`output`, #1412) under Nodes. A kit that sorts its own `[[menu]]`
//! entries into folders gets the same folders here, so a renderer with a
//! hundred nodes needs nothing new in its manifest.
use super::kit_manifest::KitManifest;
use super::kit_materials::KitMaterialKind;

/// The command that adds a kit material; a `[[menu]]` entry running it
/// says which folder the kind belongs in.
const CREATE: &str = "operandi.shader.create";

/// One kit's part of Add Layer.
#[derive(Clone, Debug, PartialEq)]
pub struct KitLayerMenu {
    pub kit: String,
    pub name: String,
    pub materials: Vec<KitLayerEntry>,
    /// Node kinds the kit doesn't sort into a folder.
    pub nodes: Vec<KitLayerEntry>,
    /// Folders of node kinds, in the kit's order.
    pub folders: Vec<(String, Vec<KitLayerEntry>)>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KitLayerEntry {
    /// `<kit id>.<name>`.
    pub kind: String,
    pub label: String,
}

impl KitLayerMenu {
    /// Every entry, in menu order.
    pub fn entries(&self) -> impl Iterator<Item = &KitLayerEntry> {
        self.materials
            .iter()
            .chain(&self.nodes)
            .chain(self.folders.iter().flat_map(|(_, list)| list))
    }
}

/// The folders of the kit's first `[[menu]]` entry that adds kind `id`
/// (`Octane/Add Node/Noise/FBM` gives Octane, Add Node, Noise). Empty when
/// the kit has no such entry.
pub(crate) fn menu_folders(manifest: &KitManifest, id: &str) -> Vec<String> {
    manifest
        .menus
        .iter()
        .find(|m| {
            let mut words = m.command.split_whitespace();
            words.next() == Some(CREATE)
                && words
                    .next()
                    .is_some_and(|w| w.strip_prefix("type:").unwrap_or(w).trim_matches('"') == id)
        })
        .map(|m| {
            let mut parts = m.segments();
            parts.pop();
            parts.into_iter().map(str::to_owned).collect()
        })
        .unwrap_or_default()
}

/// Add Layer's kit sub-menus for `kinds`, in the order the kits loaded.
pub fn kit_layer_menus(kinds: &[KitMaterialKind]) -> Vec<KitLayerMenu> {
    let mut menus: Vec<KitLayerMenu> = Vec::new();
    // A Shading Model is chosen on a Material instead.
    for kind in kinds.iter().filter(|k| k.renderer.is_none()) {
        let at = menus
            .iter()
            .position(|m| m.kit == kind.kit)
            .unwrap_or_else(|| {
                menus.push(KitLayerMenu {
                    kit: kind.kit.clone(),
                    name: kind.kit_name.clone(),
                    materials: vec![],
                    nodes: vec![],
                    folders: vec![],
                });
                menus.len() - 1
            });
        let entry = KitLayerEntry {
            kind: kind.id.clone(),
            label: kind.label.clone(),
        };
        let menu = &mut menus[at];
        if kind.output.is_none() {
            menu.materials.push(entry);
            continue;
        }
        match kind.menu_folders.get(shared_folders(kinds, &kind.kit)..) {
            Some(own) if !own.is_empty() => {
                let folder = own.join(" / ");
                match menu.folders.iter_mut().find(|(name, _)| *name == folder) {
                    Some((_, list)) => list.push(entry),
                    None => menu.folders.push((folder, vec![entry])),
                }
            }
            _ => menu.nodes.push(entry),
        }
    }
    menus
}

/// How many leading folders all of `kit`'s sorted node kinds share
/// (Octane, Add Node): they say nothing Add Layer > kit > Nodes doesn't.
fn shared_folders(kinds: &[KitMaterialKind], kit: &str) -> usize {
    let mut paths = kinds
        .iter()
        .filter(|k| k.kit == kit && k.output.is_some() && !k.menu_folders.is_empty())
        .map(|k| &k.menu_folders);
    let Some(first) = paths.next() else {
        return 0;
    };
    paths.fold(first.len(), |n, path| {
        first
            .iter()
            .zip(path)
            .take(n)
            .take_while(|(a, b)| a == b)
            .count()
    })
}
