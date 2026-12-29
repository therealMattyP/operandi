//! Scene image ("clip") edits behind the Images list (spec MIT-39..44,
//! issue #1743): rename, delete and replace an image for everything that
//! uses it. Each is one undo step, through the shader tree's edit path.
use super::*;
use crate::render::image_sequence::{self, ImageSequence, SequenceSettings};

/// One Images list edit on scene image `image`.
#[derive(Clone, Debug, PartialEq)]
pub enum ClipEdit {
    /// MIT-39: only the image's name in the scene; the file keeps its own.
    Rename { image: u64, name: String },
    /// MIT-42: the image leaves the scene. Layers that showed it stay with
    /// all their settings but no image, named `(none) (Image)` while their
    /// name was the one made for it; Backdrops and camera backgrounds
    /// showing it show nothing.
    Delete { image: u64 },
    /// MIT-41: another picture file for every user of the image. The old
    /// entry goes; a new one named after the new file comes last (or the
    /// scene's entry for that file, when it has one, MIT-02). Layers keep
    /// their settings, and names made for the old image follow (MIT-12).
    Replace {
        image: u64,
        path: String,
        width: u32,
        height: u32,
    },
    /// IMS-01: a loaded image sequence as a new image. `path` is the picked
    /// file. The files found are part of the edit, so doing it again gives
    /// the same scene.
    AddSequence {
        path: String,
        sequence: Box<ImageSequence>,
        width: u32,
        height: u32,
    },
    /// IMS-09: an image sequence's settings.
    SetSequence {
        image: u64,
        settings: SequenceSettings,
    },
}

/// Applies `edit`; returns the undo step's name.
pub(super) fn clip_edit(candidate: &mut crate::Scene, edit: ClipEdit) -> crate::Result<String> {
    match edit {
        ClipEdit::Rename { image, name } => rename(candidate, image, name),
        ClipEdit::Delete { image } => {
            find(candidate, image)?;
            repoint(candidate, image, None);
            candidate.images.retain(|i| i.id != image);
            Ok("Delete Image".into())
        }
        ClipEdit::Replace {
            image,
            path,
            width,
            height,
        } => {
            let old = find(candidate, image)?;
            if old.path == path && old.sequence.is_none() {
                return Ok("Replace Image".into());
            }
            // The old entry's name is freed first, so the new one may take
            // it when the file names match; the new one comes last with a
            // fresh id (MIT-41) and a new image's own defaults (MIT-05).
            if let Some(entry) = candidate.images.iter_mut().find(|i| i.id == image) {
                entry.name.clear();
            }
            let new = candidate.image_for_path(&path, width, height)?;
            if let Some(entry) = candidate.images.iter_mut().find(|i| i.id == image) {
                entry.name = old.name.clone();
            }
            // Names made for the old image are read while it is still known.
            repoint(candidate, image, Some(new));
            candidate.images.retain(|i| i.id != image);
            Ok("Replace Image".into())
        }
        ClipEdit::AddSequence {
            path,
            sequence,
            width,
            height,
        } => {
            image_sequence::add(candidate, &path, *sequence, (width, height))?;
            Ok("Load Image Sequence".into())
        }
        ClipEdit::SetSequence { image, settings } => {
            image_sequence::set(candidate, image, settings)?;
            Ok("Image Sequence Settings".into())
        }
    }
}

fn find(scene: &crate::Scene, image: u64) -> crate::Result<crate::backdrop::SceneImage> {
    scene
        .images
        .iter()
        .find(|i| i.id == image)
        .cloned()
        .ok_or_else(|| "No such image in the scene".into())
}

fn rename(candidate: &mut crate::Scene, image: u64, name: String) -> crate::Result<String> {
    let name = name.trim().to_owned();
    if name.is_empty() {
        return Err("An image needs a name".into());
    }
    // Image names stay unique, as every load keeps them (BD-03), so a
    // command line can name an image.
    if candidate
        .images
        .iter()
        .any(|i| i.id != image && i.name == name)
    {
        return Err(format!("Another image is already named {name}"));
    }
    let entry = candidate
        .images
        .iter_mut()
        .find(|i| i.id == image)
        .ok_or("No such image in the scene")?;
    entry.name = name;
    Ok("Rename Image".into())
}

/// Every user of image `from` shows `to` instead: image layers (their
/// automatic names following, MIT-12), Backdrops and camera backgrounds.
fn repoint(candidate: &mut crate::Scene, from: u64, to: Option<u64>) {
    let layers: Vec<NodeId> = candidate
        .shader_tree
        .nodes
        .iter()
        .filter(|n| candidate.shader_tree.layer_image(n.id) == Some(from))
        .map(|n| n.id)
        .collect();
    for id in layers {
        if let Some(i) = candidate.shader_tree.index(id)
            && let NodeKind::Texture(TextureLayer {
                source: TextureSource::ImageMap { image, .. },
                ..
            }) = &mut candidate.shader_tree.nodes[i].kind
        {
            *image = to;
        }
        candidate.follow_image_name(id, Some(from));
    }
    for item in &mut candidate.items {
        if let Some(b) = &mut item.backdrop
            && b.image == Some(from)
        {
            b.image = to;
        }
        if let Some(c) = &mut item.camera
            && c.background.image == Some(from)
        {
            c.background.image = to;
        }
    }
}
