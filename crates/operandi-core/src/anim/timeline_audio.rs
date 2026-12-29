//! The sound on the timeline (spec TA-01..13): one WAV the scene links to,
//! and its Start Time, Scrub and Mute. This file holds the data, the edits
//! and finding the file again; the app plays it (its `anim/sound/`).
//!
//! The scene never contains the sound, only where it is (TA-01). Beside the
//! usual path a saved scene keeps the way from the scene file to the WAV, so
//! a moved folder that holds both still finds it, in a project or not
//! (TA-09). While the WAV is missing both places are kept, so saving loses
//! neither (TA-13).
use crate::time_tick::Tick;
use crate::{Command, Editor, Result, Scene, animation, project_paths};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::io::{ErrorKind, Read, Seek, SeekFrom};
use std::path::{Component, Path, PathBuf};

/// The WAV on the timeline.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AudioClip {
    /// The WAV's full path (`project:` in a file saved in a project).
    pub file: String,
    /// In a saved file, the way from the scene file's folder to the WAV
    /// (`../sound/voice.wav`). In memory it is only set while the WAV is
    /// missing: the full path that way leads to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<String>,
}

impl AudioClip {
    /// Where the WAV is now; `None` while it is missing.
    pub fn found(&self) -> Option<&Path> {
        self.places().find(|p| p.is_file())
    }

    /// Where the WAV belongs, for a message: beside the scene as it was
    /// saved when that is known.
    pub fn expected(&self) -> &str {
        self.beside.as_deref().unwrap_or(&self.file)
    }

    fn places(&self) -> impl Iterator<Item = &Path> {
        self.beside.iter().chain([&self.file]).map(Path::new)
    }
}

fn is_true(b: &bool) -> bool {
    *b
}
fn is_false(b: &bool) -> bool {
    !*b
}
fn yes() -> bool {
    true
}
fn is_zero(t: &Tick) -> bool {
    *t == Tick::ZERO
}

/// The timeline's one sound slot and its settings (TA-01, TA-03). The
/// settings belong to the timeline: loading, replacing or removing a clip
/// leaves them alone (TA-01b).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TimelineAudio {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<AudioClip>,
    /// Start Time: when the clip begins. A time, not a frame number, so it
    /// may lie between frames and a new frame rate keeps it (TA-04, TA-07).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub start: Tick,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub scrub: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    pub mute: bool,
}

impl Default for TimelineAudio {
    fn default() -> Self {
        TimelineAudio {
            clip: None,
            start: Tick::ZERO,
            scrub: true,
            mute: false,
        }
    }
}

impl TimelineAudio {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// Whether a scene needs the version that knows timeline sound.
pub(crate) fn has_timeline_audio(scene: &Scene) -> bool {
    !scene.animation.audio.is_default()
}

// ------------------------------------------------------------ the WAV file

/// Refuses a file that isn't a WAV Operandi can read, or that is cut short.
/// Reads the header only, so a long recording is quick to check.
pub fn check_wav(path: &Path) -> Result<()> {
    let name = path.file_name().unwrap_or(path.as_os_str());
    let name = name.to_string_lossy();
    let unreadable = |e: std::io::Error| match e.kind() {
        ErrorKind::NotFound => format!("There is no file {}", path.display()),
        _ => format!("Couldn't read {name}: {e}"),
    };
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let about = file.metadata().map_err(unreadable)?;
    if !about.is_file() {
        return Err(format!("{name} isn't a file"));
    }
    let reader = hound::WavReader::new(std::io::BufReader::new(file)).map_err(|e| match e {
        hound::Error::Unsupported => {
            format!("{name} is a kind of WAV Operandi can't read. Save it as a plain PCM WAV")
        }
        e => format!("{name} isn't a WAV file, or it is damaged ({e})"),
    })?;
    if reader.duration() == 0 || reader.spec().sample_rate == 0 {
        return Err(format!("{name} has no sound in it"));
    }
    // hound stops where the sound data starts; the four bytes before are
    // how long the file says that data is.
    let mut file = reader.into_inner();
    let mut length = [0u8; 4];
    file.seek(SeekFrom::Current(-(length.len() as i64)))
        .and_then(|_| file.read_exact(&mut length))
        .map_err(unreadable)?;
    let start = file.stream_position().map_err(unreadable)?;
    if start + u64::from(u32::from_le_bytes(length)) > about.len() {
        return Err(format!("{name} is damaged: it ends before its sound does"));
    }
    Ok(())
}

// ------------------------------------------------------------ saved places

/// `scene` as it is written to `scene_file`: its clip with the way from
/// there to the WAV. `original` is the scene before its paths were made
/// project-relative. `None` without a clip (no clone for the common case).
pub(crate) fn with_saved_place(
    scene: &Scene,
    original: &Scene,
    scene_file: &Path,
) -> Option<Scene> {
    let clip = original.animation.audio.clip.as_ref()?;
    let folder = std::path::absolute(scene_file).ok()?.parent()?.to_owned();
    let beside = way_to(&folder, Path::new(clip.expected()));
    let mut out = scene.clone();
    out.animation.audio.clip.as_mut()?.beside = beside;
    Some(out)
}

/// Finds the clip of a scene read from `scene_file` again (TA-09, TA-10),
/// after its `project:` path was turned back into a full one. The place
/// beside the scene wins: a copied folder uses its own copy of the WAV.
pub(crate) fn resolve(scene: &mut Scene, scene_file: &Path) {
    let has_way = |s: &Scene| {
        let clip = s.animation.audio.clip.as_ref();
        clip.is_some_and(|c| c.beside.is_some())
    };
    if !has_way(scene) {
        return;
    }
    let Some(clip) = &mut scene.animation.audio.clip else {
        return;
    };
    let places = clip.beside.take().map(|way| follow(&way, scene_file));
    let places = places.unwrap_or_default();
    let saved = PathBuf::from(&clip.file);
    match places.iter().find(|p| p.is_file()) {
        Some(found) if !same_file(found, &saved) => {
            clip.file = found.to_string_lossy().into_owned();
        }
        Some(_) => {}
        None if saved.is_file() => {}
        None => {
            let beside = places.first().filter(|p| **p != saved);
            clip.beside = beside.map(|p| p.to_string_lossy().into_owned());
        }
    }
}

fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || a.canonicalize()
            .is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
}

/// The way from `folder` to `file` with forward slashes, climbing with
/// `..` where needed; `None` when there is none (another drive) or `file`
/// isn't a full path.
fn way_to(folder: &Path, file: &Path) -> Option<String> {
    if !file.is_absolute() {
        return None;
    }
    if let Some(inside) = project_paths::relative_to(folder, file) {
        return Some(inside);
    }
    // Links resolved, so that a folder reached by two names (/tmp and
    // /private/tmp) is seen as one.
    let real = |folder: &Path| folder.canonicalize().ok();
    let real_pair = real(folder).zip(file.parent().and_then(real));
    match real_pair {
        Some((from, to)) => climb(&from, &to.join(file.file_name()?)),
        None => climb(folder, file),
    }
}

fn climb(folder: &Path, file: &Path) -> Option<String> {
    let from: Vec<_> = folder.components().collect();
    let to: Vec<_> = file.components().collect();
    let shared = from.iter().zip(&to).take_while(|(a, b)| a == b).count();
    let plain = |c: &Component| match c {
        Component::Normal(name) => name.to_str().map(str::to_owned),
        _ => None,
    };
    let down: Option<Vec<String>> = to[shared..].iter().map(plain).collect();
    let up = from[shared..]
        .iter()
        .map(|c| plain(c).map(|_| "..".to_owned()));
    let mut parts: Vec<String> = up.collect::<Option<_>>()?;
    parts.extend(down?);
    (shared > 0).then(|| parts.join("/"))
}

/// Where `way` leads from `scene_file`, best first: as the folders are
/// written, then with links resolved. Empty for a way that isn't one.
fn follow(way: &str, scene_file: &Path) -> Vec<PathBuf> {
    let Some(folder) = std::path::absolute(scene_file)
        .ok()
        .and_then(|f| f.parent().map(Path::to_owned))
    else {
        return Vec::new();
    };
    let walk = |mut at: PathBuf| {
        for part in way.split('/') {
            let mut pieces = Path::new(part).components();
            match (pieces.next(), pieces.next()) {
                (Some(Component::ParentDir), None) => at.pop().then_some(())?,
                (Some(Component::Normal(name)), None) => at.push(name),
                _ => return None,
            }
        }
        Some(at)
    };
    let real = folder.canonicalize().ok();
    [Some(folder), real]
        .into_iter()
        .flatten()
        .filter_map(walk)
        .collect()
}

/// What to tell someone who opened a scene whose WAV is missing (TA-10).
pub fn missing_message(scene: &Scene) -> Option<String> {
    let clip = scene.animation.audio.clip.as_ref()?;
    if clip.found().is_some() {
        return None;
    }
    Some(format!(
        "This scene's sound file is missing:\n\n{}\n\n\
         The scene keeps its link. Put the file back and open the scene again, \
         or load another file.",
        clip.expected()
    ))
}

// ------------------------------------------------------------ edits

impl Editor {
    /// TA-02: puts the WAV at `path` on the timeline, in place of the one
    /// there; one undo step (TA-11).
    pub fn load_timeline_audio(&mut self, path: &Path) -> Result<()> {
        let path = std::path::absolute(path).map_err(|e| format!("Couldn't read the path: {e}"))?;
        check_wav(&path)?;
        let file = path.to_str().ok_or("The sound file's path isn't Unicode")?;
        let clip = AudioClip {
            file: file.into(),
            beside: None,
        };
        self.timeline_audio_step("Load Audio to Timeline", |_, audio| {
            audio.clip = Some(clip);
        })
    }

    /// Takes the sound off the timeline; the WAV itself stays (TA-11).
    pub fn remove_timeline_audio(&mut self) -> Result<()> {
        if self.scene.animation.audio.clip.is_none() {
            return Err(NO_SOUND.into());
        }
        self.timeline_audio_step("Remove Audio from Timeline", |_, audio| {
            audio.clip = None;
        })
    }

    /// Start Time, Scrub and Mute; what isn't given stays. One undo step.
    pub fn set_timeline_audio(
        &mut self,
        start: Option<Tick>,
        scrub: Option<bool>,
        mute: Option<bool>,
    ) -> Result<()> {
        self.timeline_audio_step("Timeline Audio Settings", |range, audio| {
            // TA-05, TA-06: kept inside the scene range when it is set,
            // and never again.
            if let Some(start) = start {
                audio.start = start.min(range.1).max(range.0);
            }
            audio.scrub = scrub.unwrap_or(audio.scrub);
            audio.mute = mute.unwrap_or(audio.mute);
        })
    }

    fn timeline_audio_step(
        &mut self,
        label: &str,
        edit: impl FnOnce((Tick, Tick), &mut TimelineAudio),
    ) -> Result<()> {
        let range = animation::scene_range(&self.scene);
        let mut audio = self.scene.animation.audio.clone();
        edit(range, &mut audio);
        self.anim_step(label, |e| {
            if e.scene.animation.audio == audio {
                return Ok(false);
            }
            e.scene.animation.audio = audio;
            Ok(true)
        })
    }
}

/// Why Remove Audio from Timeline can't run.
pub const NO_SOUND: &str = "There is no sound on the timeline";

// ------------------------------------------------------------ commands

pub const LOAD: &str = "operandi.audio.load";
pub const REMOVE: &str = "operandi.audio.remove";
pub const SETTINGS: &str = "operandi.audio.settings";
pub const QUERY: &str = "operandi.audio.query";

/// The `operandi.audio.*` commands (command_registry/commands/timeline_audio.rs).
pub(crate) fn run(
    e: &mut Editor,
    name: &str,
    a: &Map<String, Value>,
) -> std::result::Result<Option<Command>, String> {
    use super::anim_commands::{flag, frames_tick, number};
    match name {
        LOAD => {
            let path = a.get("filename").and_then(Value::as_str);
            e.load_timeline_audio(Path::new(path.ok_or("Choose a WAV file")?))?;
        }
        REMOVE => e.remove_timeline_audio()?,
        SETTINGS => {
            let start = match (number(a, "start")?, number(a, "startTime")?) {
                (Some(_), Some(_)) => return Err("Give start or startTime, not both".into()),
                (Some(frame), None) => Some(frames_tick(e.scene.time.rate, frame)),
                (None, seconds) => seconds.map(Tick::from_seconds),
            };
            e.set_timeline_audio(start, flag(a, "scrub")?, flag(a, "mute")?)?;
        }
        // Answered by `answer` (a query changes nothing).
        QUERY => {}
        _ => return Err(format!("Unknown command {name}")),
    }
    Ok(None)
}

/// `operandi.audio.query`'s JSON; other names: `None`.
pub fn answer(e: &Editor, name: &str) -> Option<Result<String>> {
    (name == QUERY).then(|| Ok(query(&e.scene).to_string()))
}

fn query(scene: &Scene) -> Value {
    let audio = &scene.animation.audio;
    let found = audio.clip.as_ref().map(|c| c.found());
    json!({
        "file": audio.clip.as_ref().map(|c| match c.found() {
            Some(path) => path.to_string_lossy().into_owned(),
            None => c.expected().to_owned(),
        }),
        "missing": found == Some(None),
        "start": animation::frames(scene.time.rate, audio.start),
        "startTime": audio.start.seconds(),
        "scrub": audio.scrub,
        "mute": audio.mute,
    })
}
