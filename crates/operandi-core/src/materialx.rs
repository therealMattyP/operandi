//! MaterialX (Stage B of docs/specs/openpbr-materialx, MX-01..08):
//! Operandi's own `.mtlx` reader and writer (no MaterialX C++), with the
//! node definitions it needs bundled from MaterialX and OpenPBR
//! (Apache-2.0; crates/operandi-core/materialx, licences in
//! docs/licenses).
//!
//! - [`material_preset`] reads a file's material into a Material preset
//!   (a material group with a Material and Image Map layers), which loads
//!   through the same `LoadPreset` command as a preset file (one undo
//!   step). A material that needs more than that is refused whole
//!   (MX-04).
//! - [`export`] writes a Material Group as an `open_pbr_surface`
//!   material, listing what it couldn't write.
use crate::Result;
use crate::preset::Preset;
use crate::shader_tree::NodeId;
use std::path::{Path, PathBuf};

pub mod baked;
pub mod colour;
mod constants;
pub mod cycles;
pub mod declared;
pub mod doc;
mod expand;
pub mod export;
pub mod from_cycles;
pub mod graph;
#[cfg(test)]
pub(crate) mod graph_eval;
pub mod graph_surface;
pub mod import;
#[cfg(test)]
mod library_probe;
pub mod network;
pub mod network_pictures;
pub mod network_simplify;
mod openpbr_mix;
pub mod saved;
pub mod source;
pub mod stdlib;
pub mod tree;
pub mod tree_graph_layer;
pub mod tree_library;
mod tree_patterns;
mod tree_relief;
pub mod tree_standard;
pub mod view;
pub mod write;

pub use import::NEEDS_NODES;

/// The file extension.
pub const EXTENSION: &str = "mtlx";

/// Where [`export`] puts baked pictures, beside the file.
const BAKED_FOLDER: &str = "textures";

/// MaterialX files bigger than this are refused (a sanity budget).
const MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;

pub(crate) fn check_file_size(bytes: u64) -> Result<()> {
    if bytes > MAX_FILE_BYTES {
        return Err(format!(
            "MaterialX is limited to {} MiB",
            MAX_FILE_BYTES / (1024 * 1024)
        ));
    }
    Ok(())
}

/// Read and parse a `.mtlx` file.
pub fn read(path: &Path) -> Result<doc::Document> {
    doc::parse(&read_text(path)?)
}

/// A `.mtlx` file's text.
fn read_text(path: &Path) -> Result<String> {
    let size = std::fs::metadata(path)
        .map_err(|e| format!("{}: {e}", path.display()))?
        .len();
    check_file_size(size).map_err(|e| format!("{}: {e}", path.display()))?;
    std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

/// The materials a file holds, by name.
pub fn material_names(doc: &doc::Document) -> Vec<String> {
    import::materials(doc)
        .iter()
        .map(|m| m.name.clone())
        .collect()
}

/// The file's material (`material`, or its first) as a Material preset,
/// with notes on anything approximated or left out. `size_of` gives a
/// picture's pixel size (the core can't read pictures).
pub fn material_preset(
    path: &Path,
    material: Option<&str>,
    size_of: &dyn Fn(&Path) -> Option<(u32, u32)>,
) -> Result<(Preset, Vec<String>)> {
    let text = read_text(path)?;
    let doc = doc::parse(&text)?;
    let folder = path.parent().unwrap_or(Path::new(""));
    import::preset_from_text(&doc, &text, material, folder, size_of)
}

/// How `file` is written in a `.mtlx` file saved in `folder`: relative when
/// it's under it, else whole. Always with `/`, which every system reads; a
/// Mac or Linux machine takes Windows' `\` for part of a file's name.
pub(crate) fn written_path(file: &Path, folder: &Path) -> String {
    let placed = file.strip_prefix(folder).unwrap_or(file);
    with_slashes(&placed.to_string_lossy(), std::path::MAIN_SEPARATOR)
}

/// `path` from a system that separates folders with `separator`, with `/`.
/// Only that one changes: on a Mac or Linux a `\` can be in a file's name.
fn with_slashes(path: &str, separator: char) -> String {
    path.replace(separator, "/")
}

/// Every picture file the document reads, as paths from its folder.
pub fn pictures(doc: &doc::Document, folder: &Path) -> Vec<PathBuf> {
    fn walk(els: &[doc::Element], folder: &Path, out: &mut Vec<PathBuf>) {
        for e in els {
            for p in &e.inputs {
                if p.ty == "filename"
                    && let Some(v) = &p.value
                    && !v.is_empty()
                {
                    out.push(folder.join(format!("{}{v}", p.fileprefix)));
                }
            }
            walk(&e.children, folder, out);
        }
    }
    let mut out = Vec::new();
    walk(&doc.elements, folder, &mut out);
    out
}

/// Write the Material Group holding `node` as MaterialX at `path`.
/// Returns what couldn't be written (MX-05's warning).
///
/// A group whose surface is a MaterialX graph covering it whole is written
/// as that graph. Otherwise:
///
/// A group the Material and Image Map writer (MX-05) can't write whole is
/// written as its surface's standard MaterialX form instead
/// (tree_standard), with pictures of what MaterialX has no node for in
/// [`BAKED_FOLDER`]; the notes then say what that form leaves out.
pub fn export(scene: &crate::Scene, node: NodeId, path: &Path) -> Result<Vec<String>> {
    let folder = path.parent().unwrap_or(Path::new(""));
    if let Some((text, notes)) = export::covering_graph(scene, node, folder)? {
        crate::persistence::write_atomic(path, text.as_bytes())?;
        return Ok(notes);
    }
    let simple = export::material_x(scene, node, folder);
    if let Ok((text, losses)) = &simple
        && losses.is_empty()
    {
        crate::persistence::write_atomic(path, text.as_bytes())?;
        return Ok(Vec::new());
    }
    let group = scene.shader_tree.get(node).and_then(|n| match n.kind {
        crate::shader_tree::NodeKind::Group(_) => Some(n.id),
        _ => n.parent,
    });
    let standard = group.and_then(|g| {
        let surface = tree_standard::group_surface(scene, g)?;
        // Without a Material only graphs covered by layers go on: the rest
        // is an error, below.
        if simple.is_err() && surface.stack.is_none() {
            return None;
        }
        // Pictures of patterns MaterialX has no node for go beside the file.
        let options = baked::BakeOptions::new(folder.join(BAKED_FOLDER));
        let baked = baked::bake(scene, None, &surface, &options);
        let name = scene.shader_tree.get(g)?.name.clone();
        // Picture paths relative to the file's folder where they're under it.
        let pictures = crate::Scene {
            images: scene
                .images
                .iter()
                .map(|i| {
                    let mut i = i.clone();
                    i.path = written_path(Path::new(&i.path), folder);
                    i
                })
                .chain(baked.images.iter().map(beside_the_file))
                .collect(),
            // Graph layers: their graphs, and the mesh their Generated
            // coordinates fit.
            shader_tree: scene.shader_tree.clone(),
            items: scene.items.clone(),
            ..Default::default()
        };
        let written = tree_standard::document_with(
            &baked.surface,
            &pictures,
            &name,
            scene.shader_tree.group_nodes(g),
        );
        Some(written.map(|(text, mut notes)| {
            notes.extend(baked.notes);
            (text, notes)
        }))
    });
    match standard {
        Some(Ok((text, notes))) => {
            crate::persistence::write_atomic(path, text.as_bytes())?;
            Ok(notes)
        }
        other => {
            let (simple, mut losses) = simple?;
            crate::persistence::write_atomic(path, simple.as_bytes())?;
            if let Some(Err(why)) = other {
                losses.push(format!("kept to the Material and Image Maps because {why}"));
            }
            Ok(losses)
        }
    }
}

/// A baked picture by its path from the file's folder.
fn beside_the_file(image: &crate::backdrop::SceneImage) -> crate::backdrop::SceneImage {
    let mut image = image.clone();
    if let Some(name) = Path::new(&image.path).file_name() {
        image.path = format!("{BAKED_FOLDER}/{}", name.to_string_lossy());
    }
    image
}

#[cfg(test)]
mod tests;
