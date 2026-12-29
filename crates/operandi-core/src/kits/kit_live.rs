//! Live sessions: a kit renderer drawing one 3D view as it changes (helper
//! protocol 2, live mode; docs/guide/src/kits/renderers.md, "Live
//! sessions"). Hydra step H4 uses it for the Storm shading mode, and the
//! Preview window for kit renderers that declare `live = true`.
//!
//! Operandi starts `<helper> live <session folder>` once per view and keeps
//! it running. It sends one JSON object per line on the helper's stdin:
//!
//! - `scene`: the whole scene, a render snapshot folder (`render_snapshot`).
//! - `update`: only what changed since (`live_delta`): a snapshot folder
//!   holding the edited meshes, plus moved meshes' transforms and whether
//!   the lights or the world changed.
//! - `view`: the view's camera and pixel size, whenever they change.
//! - `pause` / `resume`: hold drawing and carry on (the Preview window).
//!
//! The helper answers on stdout, one `key: value` line each: `frames:` (the
//! shared pictures file), `frame: <slot> <sequence>` (a new picture),
//! `applied: <seq>` (an edit's folder was read), `scene: <seq>` (notes for
//! that scene follow), `note:`, `status:` and `error:` (an edit it couldn't
//! make: the next snapshot goes whole).
//!
//! Pictures come back through the shared file, read here with plain reads
//! (no memory mapping on this side, so no unsafe code): two slots written
//! in turn, each guarded by a sequence number that is odd while the
//! helper writes it. A picture is kept only if its number is the one
//! announced and unchanged after the read; a newer picture replaces an
//! older one not yet shown, so the view never falls behind.
//!
//! The helper is its own process: if it crashes the session says so
//! ([`LiveState::Exited`]) and Operandi carries on; a new session starts
//! it again.

use super::helper_start::StartHelper;
use crate::Result;
use crate::kit_render::{KitRenderer, RENDERER_ENV};
use crate::live_delta::{self, Edit};
use crate::render_snapshot::{self, Snapshot};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex};

/// The frames file's first bytes.
pub const FRAMES_MAGIC: &[u8; 8] = b"OPHYLIV1";
/// Where the pixels start; the header is before.
pub const FRAMES_HEADER: u64 = 4096;
/// Slot headers start here, 64 bytes each.
const SLOT_HEADERS: u64 = 32;
const SLOT_HEADER_BYTES: u64 = 64;
/// Most stderr lines shown when the helper stops.
const ERROR_LINES: usize = 5;

/// What the view looks through, in the helper's terms: a camera at `eye`
/// looking along `forward`, the picture `width` × `height` pixels.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveView {
    pub width: u32,
    pub height: u32,
    pub eye: [f64; 3],
    pub right: [f64; 3],
    pub up: [f64; 3],
    pub forward: [f64; 3],
    pub orthographic: bool,
    /// Perspective: the tangents of half the horizontal and vertical field
    /// of view. Orthographic: half the picture's width and height, metres.
    pub half: [f64; 2],
    /// The near clip, metres.
    pub near: f64,
    /// The far clip; 0 lets the helper fit it to the scene.
    pub far: f64,
}

/// One picture from the helper: premultiplied 8-bit sRGB colour and the
/// distance along the view axis (metres, `f32::MAX` where nothing drew),
/// both top row first.
#[derive(Clone, Debug, PartialEq)]
pub struct LiveFrame {
    /// Grows with every picture.
    pub sequence: u64,
    pub width: u32,
    pub height: u32,
    /// The `view` it was drawn from and the last edit in it.
    pub view_seq: u64,
    pub scene_seq: u64,
    /// The renderer says nothing more will come for this state.
    pub converged: bool,
    pub rgba: Vec<u8>,
    /// Little-endian `f32` per pixel, as uploaded.
    pub depth: Vec<u8>,
}

impl LiveFrame {
    /// The colour at pixel (`x`, `y`) from the top left.
    pub fn colour(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[i],
            self.rgba[i + 1],
            self.rgba[i + 2],
            self.rgba[i + 3],
        ]
    }
    /// The distance at pixel (`x`, `y`).
    pub fn distance(&self, x: u32, y: u32) -> f32 {
        let i = ((y * self.width + x) * 4) as usize;
        f32::from_le_bytes([
            self.depth[i],
            self.depth[i + 1],
            self.depth[i + 2],
            self.depth[i + 3],
        ])
    }
}

/// Where a session is.
#[derive(Clone, Debug, PartialEq)]
pub enum LiveState {
    /// Running, no picture yet.
    Starting,
    /// Running, pictures coming.
    Running,
    /// The helper stopped (crashed, or exited on its own): why.
    Exited(String),
}

/// What the stdout reader shares with the session.
#[derive(Default)]
struct Shared {
    frames: Option<std::fs::File>,
    latest: Option<LiveFrame>,
    /// The newest picture handed out, so an older one never replaces it.
    shown: u64,
    any_frame: bool,
    status: String,
    notes: Vec<String>,
    errors: Vec<String>,
    last_error: Option<String>,
    applied: u64,
}

/// A running live helper for one view.
pub struct LiveSession {
    label: String,
    child: Child,
    stdin: Option<ChildStdin>,
    folder: PathBuf,
    shared: Arc<Mutex<Shared>>,
    next_seq: u64,
    sent_view: Option<LiveView>,
    view_seq: u64,
    /// The scene the helper has (what the last edit made it).
    sent: Option<Snapshot>,
    /// Edit folders not yet read by the helper: (seq, folder).
    pending: Vec<(u64, PathBuf)>,
    exited: Option<String>,
}

impl LiveSession {
    /// Start `renderer`'s helper in live mode.
    pub fn start(renderer: &KitRenderer) -> Result<Self> {
        let who = &renderer.label;
        let helper = renderer
            .helper
            .as_ref()
            .ok_or_else(|| format!("{who} has no helper for this computer"))?;
        Self::start_program(helper, renderer, &[])
    }

    /// Start `program` as `renderer`'s live helper, with `args` before
    /// `live <folder>` (tests run stand-in helpers through an interpreter).
    pub fn start_program(program: &Path, renderer: &KitRenderer, args: &[&str]) -> Result<Self> {
        let who = renderer.label.clone();
        std::fs::create_dir_all(&renderer.cache_dir).map_err(|e| {
            format!(
                "{who}: can't make its cache folder {}: {e}",
                renderer.cache_dir.display()
            )
        })?;
        let folder = render_snapshot::scratch_folder("live")?;
        let stderr = std::fs::File::create(folder.join("stderr.txt"))
            .map_err(|e| format!("{who}: can't start: {e}"))?;
        let mut child = super::no_console::no_console_window(&mut Command::new(program))
            .args(args)
            .arg("live")
            .arg(&folder)
            .current_dir(&renderer.kit_dir)
            .env(
                "OPERANDI_KIT_PROTOCOL",
                crate::kit_render::HELPER_PROTOCOL.to_string(),
            )
            .env("OPERANDI_KIT_DIR", &renderer.kit_dir)
            .env("OPERANDI_KIT_CACHE", &renderer.cache_dir)
            .env(RENDERER_ENV, &renderer.name)
            .envs(renderer.env.iter().map(|(k, v)| (k, v)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(stderr)
            .start_helper()
            .map_err(|e| format!("{who}: can't start its helper program: {e}"))?;
        let shared = Arc::new(Mutex::new(Shared::default()));
        if let Some(out) = child.stdout.take() {
            let shared = Arc::clone(&shared);
            std::thread::Builder::new()
                .name("live-helper-reader".into())
                .spawn(move || {
                    for line in std::io::BufReader::new(out).lines().map_while(|l| l.ok()) {
                        read_line(&shared, &line);
                    }
                })
                .map_err(|e| format!("{who}: can't start: {e}"))?;
        }
        Ok(Self {
            label: who,
            stdin: child.stdin.take(),
            child,
            folder,
            shared,
            next_seq: 1,
            sent_view: None,
            view_seq: 0,
            sent: None,
            pending: Vec::new(),
            exited: None,
        })
    }

    /// The renderer's name.
    pub fn label(&self) -> &str {
        &self.label
    }

    /// Where the session is; notices a helper that has stopped.
    pub fn state(&mut self) -> LiveState {
        if let Some(why) = &self.exited {
            return LiveState::Exited(why.clone());
        }
        if let Some(status) = self.child.try_wait().ok().flatten() {
            let how = match status.code() {
                Some(0) => "it stopped".to_owned(),
                Some(c) => format!("exit code {c}"),
                None => "it crashed".to_owned(),
            };
            let stderr =
                std::fs::read_to_string(self.folder.join("stderr.txt")).unwrap_or_default();
            let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
            let tail = lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n");
            let why = if tail.is_empty() {
                format!("{}: the helper stopped ({how})", self.label)
            } else {
                format!("{}: the helper stopped ({how}):\n{tail}", self.label)
            };
            self.exited = Some(why.clone());
            self.stdin = None;
            return LiveState::Exited(why);
        }
        if lock(&self.shared).any_frame {
            LiveState::Running
        } else {
            LiveState::Starting
        }
    }

    /// Send the view's camera if it changed; true when it was sent.
    pub fn send_view(&mut self, view: &LiveView) -> bool {
        if self.sent_view.as_ref() == Some(view) {
            return false;
        }
        self.view_seq += 1;
        let v3 = |v: [f64; 3]| serde_json::json!(v);
        let line = serde_json::json!({
            "cmd": "view",
            "seq": self.view_seq,
            "width": view.width,
            "height": view.height,
            "eye": v3(view.eye),
            "right": v3(view.right),
            "up": v3(view.up),
            "forward": v3(view.forward),
            "orthographic": view.orthographic,
            "half": view.half,
            "near": view.near,
            "far": view.far,
        });
        self.sent_view = Some(view.clone());
        self.send(&line);
        true
    }

    /// The last view sent's number (frames carry the one they drew).
    pub fn view_seq(&self) -> u64 {
        self.view_seq
    }

    /// The last scene edit sent's number (0 before the first): a frame
    /// whose `scene_seq` is at least this shows it.
    pub fn scene_seq(&self) -> u64 {
        self.next_seq - 1
    }

    /// Hold drawing (`pause`) or carry on (`resume`): the Preview
    /// window's Pause. A renderer that can pause itself keeps its samples.
    pub fn set_paused(&mut self, paused: bool) {
        let cmd = if paused { "pause" } else { "resume" };
        self.send(&serde_json::json!({ "cmd": cmd }));
    }

    /// Bring the helper's scene to `snapshot`: the whole scene the first
    /// time (or after an edit the helper couldn't make), otherwise only
    /// what changed. Returns the edit sent.
    pub fn send_scene(&mut self, snapshot: Snapshot) -> Result<Edit> {
        let failed = !std::mem::take(&mut lock(&self.shared).errors).is_empty();
        let edit = match (&self.sent, failed) {
            (Some(old), false) => live_delta::diff(old, &snapshot),
            _ => Edit::Scene,
        };
        self.forget_read_folders();
        let seq = self.next_seq;
        match &edit {
            Edit::None => return Ok(edit),
            Edit::Scene => {
                let dir = self.folder.join(format!("edit-{seq}"));
                render_snapshot::write(&snapshot, &dir)?;
                self.send(&serde_json::json!({
                    "cmd": "scene",
                    "seq": seq,
                    "snapshot": dir,
                }));
                self.pending.push((seq, dir));
            }
            Edit::Update(u) => {
                let snapshot_dir = if u.meshes.is_empty() && !u.lights && !u.world {
                    None
                } else {
                    let dir = self.folder.join(format!("edit-{seq}"));
                    render_snapshot::write(&live_delta::update_snapshot(&snapshot, u), &dir)?;
                    Some(dir)
                };
                let transforms: Vec<Vec<f64>> = u
                    .transforms
                    .iter()
                    .map(|(k, m)| {
                        std::iter::once(*k as f64)
                            .chain(m.iter().map(|&v| f64::from(v)))
                            .collect()
                    })
                    .collect();
                self.send(&serde_json::json!({
                    "cmd": "update",
                    "seq": seq,
                    "snapshot": snapshot_dir.clone().unwrap_or_default(),
                    "meshes": u.meshes,
                    "transforms": transforms,
                    "lights": u.lights,
                    "world": u.world,
                }));
                if let Some(dir) = snapshot_dir {
                    self.pending.push((seq, dir));
                }
            }
        }
        self.next_seq += 1;
        self.sent = Some(snapshot);
        Ok(edit)
    }

    /// The newest picture not yet taken, if one came.
    pub fn take_frame(&self) -> Option<LiveFrame> {
        lock(&self.shared).latest.take()
    }

    /// The helper's last `status:` line (empty once it draws).
    pub fn status(&self) -> String {
        lock(&self.shared).status.clone()
    }

    /// The last edit the helper couldn't make (the next went whole).
    pub fn last_error(&self) -> Option<String> {
        lock(&self.shared).last_error.clone()
    }

    /// The current scene's notes (what the renderer can't draw).
    pub fn notes(&self) -> Vec<String> {
        lock(&self.shared).notes.clone()
    }

    /// The session's folder (its edits and the pictures file).
    pub fn folder(&self) -> &Path {
        &self.folder
    }

    fn send(&mut self, line: &serde_json::Value) {
        let Some(stdin) = self.stdin.as_mut() else {
            return;
        };
        // A helper that has gone shows in `state`; the write just fails.
        if writeln!(stdin, "{line}")
            .and_then(|()| stdin.flush())
            .is_err()
        {
            self.stdin = None;
        }
    }

    /// Delete the edit folders the helper has read.
    fn forget_read_folders(&mut self) {
        let applied = lock(&self.shared).applied;
        self.pending.retain(|(seq, dir)| {
            let read = *seq <= applied;
            if read {
                let _ = std::fs::remove_dir_all(dir);
            }
            !read
        });
    }
}

impl Drop for LiveSession {
    fn drop(&mut self) {
        self.send(&serde_json::json!({ "cmd": "quit" }));
        self.stdin = None;
        // Give it a moment to leave on its own, then stop it.
        let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
        while std::time::Instant::now() < until {
            if self.child.try_wait().ok().flatten().is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        if self.child.try_wait().ok().flatten().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
        if !crate::kit_render::keep_folders() {
            let _ = std::fs::remove_dir_all(&self.folder);
        }
    }
}

fn lock(shared: &Mutex<Shared>) -> std::sync::MutexGuard<'_, Shared> {
    shared.lock().unwrap_or_else(|e| e.into_inner())
}

/// One stdout line from the helper.
fn read_line(shared: &Mutex<Shared>, line: &str) {
    let Some((key, rest)) = line.split_once(':') else {
        return;
    };
    let rest = rest.trim();
    match key.trim() {
        "frames" => {
            lock(shared).frames = std::fs::File::open(rest).ok();
        }
        "frame" => {
            let mut parts = rest.split_whitespace().map(|p| p.parse::<u64>().ok());
            let (Some(Some(slot)), Some(Some(sequence))) = (parts.next(), parts.next()) else {
                return;
            };
            // Read without holding the lock, so the UI never waits on it.
            let file = lock(shared)
                .frames
                .as_ref()
                .and_then(|f| f.try_clone().ok());
            let Some(file) = file else { return };
            if let Ok(Some(frame)) = read_frame(&file, slot, sequence) {
                let mut s = lock(shared);
                if frame.sequence > s.shown {
                    s.shown = frame.sequence;
                    s.any_frame = true;
                    s.latest = Some(frame);
                }
            }
        }
        "applied" => {
            if let Ok(seq) = rest.parse::<u64>() {
                let mut s = lock(shared);
                s.applied = s.applied.max(seq);
            }
        }
        "scene" => lock(shared).notes.clear(),
        "note" if !rest.is_empty() => {
            let mut s = lock(shared);
            if !s.notes.iter().any(|n| n == rest) {
                s.notes.push(rest.to_owned());
            }
        }
        "status" => lock(shared).status = rest.to_owned(),
        "error" => {
            let mut s = lock(shared);
            s.errors.push(rest.to_owned());
            s.last_error = Some(rest.to_owned());
        }
        _ => {}
    }
}

fn read_at(file: &std::fs::File, buf: &mut [u8], offset: u64) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_exact_at(file, buf, offset)
    }
    #[cfg(windows)]
    {
        let mut done = 0;
        while done < buf.len() {
            let n = std::os::windows::fs::FileExt::seek_read(
                file,
                &mut buf[done..],
                offset + done as u64,
            )?;
            if n == 0 {
                return Err(std::io::ErrorKind::UnexpectedEof.into());
            }
            done += n;
        }
        Ok(())
    }
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}
fn u64_at(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap_or([0; 8]))
}

/// Picture `sequence` from `slot` of the frames file; `None` when the
/// helper has moved on (the slot holds another picture, or changed while
/// it was read).
pub fn read_frame(
    file: &std::fs::File,
    slot: u64,
    sequence: u64,
) -> std::io::Result<Option<LiveFrame>> {
    let mut header = [0u8; 32];
    read_at(file, &mut header, 0)?;
    if &header[0..8] != FRAMES_MAGIC || u32_at(&header, 8) != 1 {
        return Err(std::io::Error::other("not a live frames file"));
    }
    let slots = u64::from(u32_at(&header, 12));
    let capacity = u64_at(&header, 16);
    if slot >= slots {
        return Ok(None);
    }
    let at = SLOT_HEADERS + SLOT_HEADER_BYTES * slot;
    let mut sh = [0u8; 64];
    read_at(file, &mut sh, at)?;
    if u64_at(&sh, 0) != sequence || sequence % 2 == 1 {
        return Ok(None);
    }
    let (width, height) = (u32_at(&sh, 8), u32_at(&sh, 12));
    let pixels = u64::from(width) * u64::from(height);
    if pixels == 0 || pixels * 8 > capacity {
        return Ok(None);
    }
    let data = u64_at(&sh, 32);
    let mut rgba = vec![0u8; (pixels * 4) as usize];
    let mut depth = vec![0u8; (pixels * 4) as usize];
    read_at(file, &mut rgba, data)?;
    read_at(file, &mut depth, data + pixels * 4)?;
    let mut after = [0u8; 8];
    read_at(file, &mut after, at)?;
    if u64::from_le_bytes(after) != sequence {
        return Ok(None);
    }
    Ok(Some(LiveFrame {
        sequence,
        width,
        height,
        view_seq: u64_at(&sh, 16),
        scene_seq: u64_at(&sh, 24),
        converged: u32_at(&sh, 40) == 1,
        rgba,
        depth,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frames file as the helper lays it out, with one picture in slot 1.
    fn frames_file(dir: &Path, seq_in_slot: u64, seq_after: Option<u64>) -> PathBuf {
        let capacity = 4 * 2 * 8u64;
        let mut b = vec![0u8; (FRAMES_HEADER + capacity * 2) as usize];
        b[0..8].copy_from_slice(FRAMES_MAGIC);
        b[8..12].copy_from_slice(&1u32.to_le_bytes());
        b[12..16].copy_from_slice(&2u32.to_le_bytes());
        b[16..24].copy_from_slice(&capacity.to_le_bytes());
        for k in 0..2u64 {
            let at = (SLOT_HEADERS + SLOT_HEADER_BYTES * k) as usize;
            b[at + 32..at + 40].copy_from_slice(&(FRAMES_HEADER + capacity * k).to_le_bytes());
        }
        let at = (SLOT_HEADERS + SLOT_HEADER_BYTES) as usize;
        b[at..at + 8].copy_from_slice(&seq_after.unwrap_or(seq_in_slot).to_le_bytes());
        b[at + 8..at + 12].copy_from_slice(&4u32.to_le_bytes());
        b[at + 12..at + 16].copy_from_slice(&2u32.to_le_bytes());
        b[at + 16..at + 24].copy_from_slice(&7u64.to_le_bytes());
        b[at + 24..at + 32].copy_from_slice(&3u64.to_le_bytes());
        b[at + 40..at + 44].copy_from_slice(&1u32.to_le_bytes());
        let data = (FRAMES_HEADER + capacity) as usize;
        for p in 0..8 {
            b[data + p * 4..data + p * 4 + 4].copy_from_slice(&[p as u8, 10, 20, 255]);
            let d = (p as f32 + 1.) * 0.5;
            b[data + 32 + p * 4..data + 32 + p * 4 + 4].copy_from_slice(&d.to_le_bytes());
        }
        let path = dir.join("frames-1.bin");
        std::fs::write(&path, b).unwrap();
        path
    }

    #[test]
    fn a_frame_is_read_from_its_slot() {
        let dir = render_snapshot::scratch_folder("live-frames-test").unwrap();
        let path = frames_file(&dir, 4, None);
        let file = std::fs::File::open(&path).unwrap();
        let f = read_frame(&file, 1, 4).unwrap().expect("the picture");
        assert_eq!((f.width, f.height, f.view_seq, f.scene_seq), (4, 2, 7, 3));
        assert!(f.converged);
        assert_eq!(f.colour(1, 1), [5, 10, 20, 255]);
        assert_eq!(f.distance(3, 0), 2.0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_slot_being_rewritten_or_holding_another_frame_is_skipped() {
        let dir = render_snapshot::scratch_folder("live-frames-stale").unwrap();
        // Announced 4, but the helper has started writing 5 there.
        let path = frames_file(&dir, 4, Some(5));
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(read_frame(&file, 1, 4).unwrap(), None);
        // A newer picture already fills it.
        let path = frames_file(&dir, 6, None);
        let file = std::fs::File::open(&path).unwrap();
        assert_eq!(read_frame(&file, 1, 4).unwrap(), None);
        // A slot that doesn't exist.
        assert_eq!(read_frame(&file, 5, 6).unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn an_older_frame_never_replaces_a_newer_one() {
        let dir = render_snapshot::scratch_folder("live-frames-order").unwrap();
        let shared = Mutex::new(Shared::default());
        let newer = frames_file(&dir, 8, None);
        read_line(&shared, &format!("frames: {}", newer.display()));
        read_line(&shared, "frame: 1 8");
        assert_eq!(lock(&shared).latest.as_ref().map(|f| f.sequence), Some(8));
        // A late line for an older picture (its slot now holds 8) is dropped.
        read_line(&shared, "frame: 1 6");
        assert_eq!(lock(&shared).shown, 8);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn helper_lines_are_read() {
        let shared = Mutex::new(Shared::default());
        read_line(&shared, "status: Starting Storm");
        read_line(&shared, "note: one");
        read_line(&shared, "scene: 2");
        read_line(&shared, "note: two");
        read_line(&shared, "applied: 2");
        read_line(&shared, "applied: 1");
        read_line(&shared, "error: mesh 3 can't be edited alone");
        read_line(&shared, "nonsense without a key");
        let s = lock(&shared);
        assert_eq!(s.status, "Starting Storm");
        assert_eq!(s.notes, ["two"]);
        assert_eq!(s.applied, 2);
        assert_eq!(s.errors.len(), 1);
    }
}
