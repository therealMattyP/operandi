//! Image sequences (spec image-sequences-2026-12-24, IMS): numbered image
//! files used as one moving image.
//!
//! A sequence is a scene image whose [`SceneImage::sequence`] is set. Its
//! `path` is the file showing at the scene's current time, written by
//! posing ([`pose`]) just as animated channels write their fields, so
//! everything that draws a scene image (viewport, Cycles, Backdrops, kit
//! renderers) shows the right file without knowing about sequences.
//!
//! - Which file shows at a frame is decided in one place,
//!   [`ImageSequence::file_at`] (IMS-11..18, IMS-20). Where the reference
//!   contradicts itself we follow its manual (spec section 8); change that
//!   function to switch a rule.
//! - The files on disk are looked up when a sequence is loaded, when a
//!   scene opens and on Reload ([`ImageSequence::find_files`]), never while
//!   posing: a timeline drag must not read folders.
//!
//! Not built: Frame Hold Type User with its per-file counts (IMS-19),
//! keys on the settings (IMS-10), the Images list's sequence entries
//! (IMS-24..26) and LXO files (IMS-27..31).
use super::backdrop::SceneImage;
use crate::shader_tree::{NodeKind, ShaderTree, TextureSource};
use crate::time_tick::Tick;
use crate::{Result, Scene};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::ops::Range;
use std::path::Path;

/// The longest number read from a file name: more digits don't fit an
/// `i64`, and no frame number is that long.
const MAX_DIGITS: usize = 18;
/// Room for rounding when a time is turned into a frame number, so frame 5
/// held as 4.9999999 still counts as 5 (IMS-11 rounds at exact halves).
const FRAME_SLACK: f64 = 1e-6;

/// What shows after the last frame (IMS-14).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EndBehavior {
    /// The last file stays.
    #[default]
    Hold,
    /// From the first file again.
    Repeat,
    /// Backwards to the first file, then forwards again.
    Mirror,
}

impl EndBehavior {
    pub const ALL: [Self; 3] = [Self::Hold, Self::Repeat, Self::Mirror];
    pub fn label(self) -> &'static str {
        match self {
            Self::Hold => "Hold",
            Self::Repeat => "Repeat",
            Self::Mirror => "Mirror",
        }
    }
}

/// What a missing number shows (IMS-17, IMS-18).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FrameHold {
    /// The nearest lower file that exists, else the lowest there is.
    #[default]
    On,
    /// Nothing: what is underneath the layer shows.
    Off,
}

impl FrameHold {
    pub const ALL: [Self; 2] = [Self::On, Self::Off];
    pub fn label(self) -> &'static str {
        match self {
            Self::On => "On",
            Self::Off => "Off",
        }
    }
}

/// A sequence's settings (IMS-09), shared by everything showing it
/// (IMS-08).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SequenceSettings {
    pub first_frame: i64,
    pub last_frame: i64,
    /// FPS Multiplier: files shown per scene frame.
    pub fps_multiplier: f64,
    pub start_frame: i64,
    pub end_behavior: EndBehavior,
    pub frame_hold: FrameHold,
}

/// A file of the sequence: its number, and how many digits the name writes
/// it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SequenceFile {
    number: i64,
    digits: usize,
}

/// The sequence part of a scene image.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ImageSequence {
    /// The files' name without the folder, the number written as one `#`
    /// per digit: `seq.[####].png` (IMS-02, IMS-03). The folder is the
    /// image path's, so moving a project moves the sequence with it.
    pub pattern: String,
    pub settings: SequenceSettings,
    /// The files on disk, by number. Looked up again each time the scene
    /// opens, so not saved.
    #[serde(skip)]
    files: Vec<SequenceFile>,
    /// Nothing shows at the current time (IMS-18). Set by posing.
    #[serde(skip)]
    blank: bool,
}

/// A file name split around its last run of digits before the extension
/// (IMS-02).
fn number_span(name: &str) -> Option<Range<usize>> {
    let stem = Path::new(name).file_stem()?.to_str()?;
    let end = stem.rfind(|c: char| c.is_ascii_digit())? + 1;
    let start = stem[..end]
        .rfind(|c: char| !c.is_ascii_digit())
        .map_or(0, |i| {
            i + stem[i..].chars().next().map_or(1, char::len_utf8)
        });
    Some(start..end)
}

/// The `[##]` part of a pattern.
fn hashes(pattern: &str) -> Option<Range<usize>> {
    let start = pattern.rfind("[#")?;
    let end = start + pattern[start..].find(']')? + 1;
    Some(start..end)
}

impl ImageSequence {
    /// The sequence the picked file belongs to (IMS-01..04), with First
    /// and Last Frame at the lowest and highest number found.
    pub fn load(picked: &Path) -> Result<Self> {
        if !picked.is_file() {
            return Err(format!("There is no file {}", picked.display()));
        }
        let name = picked
            .file_name()
            .and_then(|n| n.to_str())
            .ok_or("That file name can't be read as text")?;
        let span = number_span(name).ok_or_else(|| {
            format!("{name} has no number in its name, so it isn't part of an image sequence")
        })?;
        if span.len() > MAX_DIGITS {
            return Err(format!("The number in {name} is too long"));
        }
        let mut out = Self {
            pattern: format!(
                "{}[{}]{}",
                &name[..span.start],
                "#".repeat(span.len()),
                &name[span.end..]
            ),
            settings: SequenceSettings {
                first_frame: 0,
                last_frame: 0,
                fps_multiplier: 1.,
                start_frame: 0,
                end_behavior: EndBehavior::Hold,
                frame_hold: FrameHold::On,
            },
            files: Vec::new(),
            blank: false,
        };
        out.find_files(picked);
        let (Some(first), Some(last)) = (out.files.first(), out.files.last()) else {
            return Err(format!("Can't read the folder of {}", picked.display()));
        };
        out.settings.first_frame = first.number;
        out.settings.last_frame = last.number;
        Ok(out)
    }

    /// The scene image's name for it: the pattern without its extension
    /// (IMS-05).
    pub fn clip_name(&self) -> String {
        let end = hashes(&self.pattern).map_or(0, |h| h.end);
        let dot = self.pattern[end..].rfind('.').map(|i| end + i);
        self.pattern[..dot.unwrap_or(self.pattern.len())].to_owned()
    }

    /// Looks up which files exist beside `path` (any file of the
    /// sequence, there or not).
    pub fn find_files(&mut self, path: &Path) {
        self.files.clear();
        let Some(span) = hashes(&self.pattern) else {
            return;
        };
        let most_digits = span.len() - 2;
        let (before, after) = (&self.pattern[..span.start], &self.pattern[span.end..]);
        let Some(entries) = path.parent().and_then(|f| std::fs::read_dir(f).ok()) else {
            return;
        };
        for entry in entries.flatten() {
            let name = entry.file_name();
            let Some(digits) = name
                .to_str()
                .and_then(|n| n.strip_prefix(before))
                .and_then(|n| n.strip_suffix(after))
            else {
                continue;
            };
            // IMS-03: as many digits as the picked file's, or fewer.
            if digits.is_empty()
                || digits.len() > most_digits.min(MAX_DIGITS)
                || !digits.bytes().all(|b| b.is_ascii_digit())
                || entry.path().is_dir()
            {
                continue;
            }
            if let Ok(number) = digits.parse() {
                self.files.push(SequenceFile {
                    number,
                    digits: digits.len(),
                });
            }
        }
        // seq.1 and seq.01 both there: the one written with more digits,
        // so the same one shows on every machine (IMS-Q01).
        self.files
            .sort_by_key(|f| (f.number, std::cmp::Reverse(f.digits)));
        self.files.dedup_by_key(|f| f.number);
    }

    /// How many files exist.
    pub fn file_count(&self) -> usize {
        self.files.len()
    }

    /// Heap memory held, for the undo history's budget.
    pub(crate) fn held_bytes(&self) -> usize {
        self.pattern.capacity() + self.files.capacity() * size_of::<SequenceFile>()
    }

    /// Whether nothing shows at the scene's current time (IMS-18).
    pub fn is_blank(&self) -> bool {
        self.blank
    }

    /// The number wanted at scene frame `frame`, whether or not that file
    /// exists (IMS-11..16).
    pub fn number_at(&self, frame: f64) -> i64 {
        let s = &self.settings;
        let count = s.last_frame.saturating_sub(s.first_frame).max(0) + 1;
        let shown = (frame * s.fps_multiplier + 0.5 + FRAME_SLACK).floor() as i64;
        let k = shown.saturating_sub(s.start_frame);
        let step = if k < 0 {
            0
        } else {
            match s.end_behavior {
                EndBehavior::Hold => k.min(count - 1),
                EndBehavior::Repeat => k % count,
                EndBehavior::Mirror if count == 1 => 0,
                EndBehavior::Mirror => {
                    let period = 2 * (count - 1);
                    let t = k % period;
                    if t < count { t } else { period - t }
                }
            }
        };
        s.first_frame.saturating_add(step)
    }

    /// The file showing at scene frame `frame`: `None` for nothing. With no
    /// files at all it is the wanted one, so the image shows as missing and
    /// says which file it looks for (IMS-21).
    fn file_at(&self, frame: f64) -> Option<SequenceFile> {
        let number = self.number_at(frame);
        if self.files.is_empty() {
            let digits = hashes(&self.pattern).map_or(0, |h| h.len() - 2);
            return Some(SequenceFile { number, digits });
        }
        let after = self.files.partition_point(|f| f.number <= number);
        let held = after.checked_sub(1).map(|i| self.files[i]);
        match self.settings.frame_hold {
            FrameHold::On => held.or(self.files.first().copied()),
            FrameHold::Off => held.filter(|f| f.number == number),
        }
    }

    /// The name of the file showing at scene frame `frame`.
    pub fn file_name_at(&self, frame: f64) -> Option<String> {
        let file = self.file_at(frame)?;
        let span = hashes(&self.pattern)?;
        Some(format!(
            "{}{:0width$}{}",
            &self.pattern[..span.start],
            file.number,
            &self.pattern[span.end..],
            width = file.digits
        ))
    }
}

impl SequenceSettings {
    pub fn validate(&self) -> Result<()> {
        if !self.fps_multiplier.is_finite() {
            return Err("FPS Multiplier must be a number".into());
        }
        Ok(())
    }
}

/// Scenes with an image sequence need the version that knows them.
pub(crate) fn has_image_sequences(scene: &Scene) -> bool {
    scene.images.iter().any(|i| i.sequence.is_some())
}

/// Points every sequence's image at the file showing at `time`.
pub fn pose(scene: &mut Scene, time: Tick) {
    if !has_image_sequences(scene) {
        return;
    }
    let frame = crate::animation::frames(scene.time.rate, time);
    // Only what changes is written: a write copies the shared list, and a
    // changed list makes the viewport build its materials again.
    let changes: Vec<(usize, Option<String>)> = scene
        .images
        .iter()
        .enumerate()
        .filter_map(|(index, image)| {
            let sequence = image.sequence.as_ref()?;
            let path = sequence.file_name_at(frame).map(|name| {
                Path::new(&image.path)
                    .with_file_name(name)
                    .to_string_lossy()
                    .into_owned()
            });
            let same = match &path {
                Some(path) => !sequence.blank && *path == image.path,
                None => sequence.blank,
            };
            (!same).then_some((index, path))
        })
        .collect();
    for (index, path) in changes {
        let image = &mut scene.images[index];
        if let Some(sequence) = &mut image.sequence {
            sequence.blank = path.is_none();
        }
        if let Some(path) = path {
            image.path = path;
        }
    }
}

/// Looks up every sequence's files again and shows the right one (scene
/// open, Reload; IMS-20, IMS-21).
pub fn refresh(scene: &mut Scene) {
    if !has_image_sequences(scene) {
        return;
    }
    for image in scene.images.iter_mut() {
        if let Some(sequence) = &mut image.sequence {
            sequence.find_files(Path::new(&image.path));
        }
    }
    let now = scene.time.current;
    pose(scene, now);
}

impl crate::Editor {
    /// Reload on image sequences: [`refresh`] on the open scene. Which
    /// files exist isn't scene data, so there is nothing to undo.
    pub fn refresh_image_sequences(&mut self) {
        if has_image_sequences(&self.scene) {
            refresh(&mut self.scene);
            self.revision = self.revision.wrapping_add(1);
        }
    }
}

/// Adds a loaded sequence as a new scene image; loading the same one again
/// makes a second (IMS-07). `path` is the picked file. Returns its id.
pub(crate) fn add(
    scene: &mut Scene,
    path: &str,
    sequence: ImageSequence,
    (width, height): (u32, u32),
) -> Result<u64> {
    if width == 0 || height == 0 {
        return Err("The image has no pixels".into());
    }
    let id = scene.images.iter().map(|i| i.id).max().unwrap_or(0) + 1;
    let name = scene.free_image_name(&sequence.clip_name());
    scene.images.push(SceneImage {
        id,
        name,
        path: path.to_owned(),
        width,
        height,
        colorspace: Default::default(),
        sequence: Some(sequence),
    });
    let now = scene.time.current;
    pose(scene, now);
    Ok(id)
}

/// Changes sequence `image`'s settings.
pub(crate) fn set(scene: &mut Scene, image: u64, settings: SequenceSettings) -> Result<()> {
    settings.validate()?;
    let entry = scene
        .images
        .iter_mut()
        .find(|i| i.id == image)
        .ok_or("No such image in the scene")?;
    let name = entry.name.clone();
    let sequence = entry
        .sequence
        .as_mut()
        .ok_or_else(|| format!("{name} is not an image sequence"))?;
    sequence.settings = settings;
    let now = scene.time.current;
    pose(scene, now);
    Ok(())
}

impl Scene {
    /// `tree` as it draws now: an image layer whose sequence shows nothing
    /// at the current time has no image, so what is underneath shows
    /// (IMS-18). Unchanged while every image shows.
    pub fn with_shown_images<'a>(&self, tree: Cow<'a, ShaderTree>) -> Cow<'a, ShaderTree> {
        let blank = |id: u64| self.images.iter().any(|i| i.id == id && i.is_blank());
        if !self.images.iter().any(SceneImage::is_blank) {
            return tree;
        }
        let mut tree = tree.into_owned();
        for node in &mut tree.nodes {
            if let NodeKind::Texture(t) = &mut node.kind
                && let TextureSource::ImageMap { image, .. } = &mut t.source
                && image.is_some_and(blank)
            {
                *image = None;
            }
        }
        Cow::Owned(tree)
    }
}

#[cfg(test)]
#[path = "image_sequence_tests.rs"]
mod tests;
