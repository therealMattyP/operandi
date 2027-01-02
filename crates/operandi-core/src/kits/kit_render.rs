//! Renderers added by kits, and helper protocol 2 that runs them (renderer
//! kits slice A; KIT-1..KIT-4; docs/guide/src/kits/renderers.md).
//!
//! One table holds every renderer the Render item's Renderer choice
//! offers: the built-in ones ([`BUILT_IN`]) and those of the kits that are
//! on. It is replaced as a whole when kits load or turn on or off
//! ([`load`], [`set_kit_renderers`]). A scene naming a renderer that isn't
//! in the table still opens and saves the name unchanged (KIT-1); Render
//! refuses ([`check`]).
//!
//! For each frame Operandi writes a render snapshot folder
//! (`render_snapshot`) and runs, in the kit's folder,
//!
//! ```text
//! <helper> render <snapshot folder> <output folder>
//! ```
//!
//! with `OPERANDI_KIT_PROTOCOL=2`, `OPERANDI_KIT_DIR`,
//! `OPERANDI_RENDER_FRAME` and `OPERANDI_KIT_CACHE` (a folder the kit keeps
//! between renders, for converted textures and the like). The helper
//! writes `combined.exr` (or `combined.png`) and `<output>.exr` for the
//! other outputs asked for, reports on stdout (`note:`, `progress:`,
//! `status:`, `picture:` lines) and exits 0 ([`run_frame`]).

use super::helper_start::StartHelper;
use super::renderer_setting::usable_buttons;
use crate::Result;
use crate::kit_folder::{FoundKit, KitState};
use crate::kit_manifest::this_platform;
use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::RwLock;
use std::time::{Duration, Instant};

/// The helper protocol renderers speak (kit API 3).
pub const HELPER_PROTOCOL: u32 = 2;

pub use crate::render_settings::{
    BUILT_IN_RENDERERS as BUILT_IN, DEFAULT_RENDERER as DEFAULT, SettingValue,
    check_renderer_id as check_id, is_built_in_renderer as is_built_in,
};

/// The cancel request a helper polls for, in its output folder.
pub const CANCEL_FILE: &str = ".cancel";

/// Set to 1 to keep each render's snapshot and output folders (for kit
/// debugging); the render's notes say where they are.
pub const KEEP_ENV: &str = "OPERANDI_KEEP_RENDER_SNAPSHOT";

/// The environment variable naming which of a helper's renderers a frame
/// is for (the `name` its `list` gave), for kits whose helper lists them.
pub const RENDERER_ENV: &str = "OPERANDI_KIT_RENDERER";

pub use super::renderer_setting::{
    ColorHint, EnabledBy, RendererButton, RendererSetting, SettingChoice, SettingKind,
    SettingSection, sent_settings, set_setting_value, setting_value,
};

/// A renderer a turned-on kit adds.
#[derive(Clone, Debug, PartialEq)]
pub struct KitRenderer {
    /// `<kit id>.<name>`: what scenes store.
    pub id: String,
    /// The renderer's name within its kit (`storm`); a helper that lists
    /// its renderers gets it in [`RENDERER_ENV`].
    pub name: String,
    /// Settings it declares, in its order (renderers a helper lists).
    pub settings: Vec<RendererSetting>,
    /// Buttons among them.
    pub buttons: Vec<RendererButton>,
    /// Why it can't render on this computer although its helper is here
    /// (a listed renderer its helper says isn't supported).
    pub unavailable: Option<String>,
    pub kit_id: String,
    pub kit_name: String,
    pub kit_dir: PathBuf,
    pub label: String,
    /// What it makes, `combined` first (`RendererDecl::output_names`).
    pub outputs: Vec<String>,
    /// The kit's command that renders a frame, for a renderer that has no
    /// helper program (kit_render_job.rs).
    pub command: Option<String>,
    /// The kit's command that draws a live view, for a renderer without a
    /// helper (kit_live_command.rs). `live` is on with it.
    pub live_command: Option<String>,
    /// Shared rows of the Render item it doesn't use ([`IGNORABLE_ROWS`]).
    pub ignores: Vec<String>,
    /// Rows it says it uses ([`USABLE_ROWS`]).
    pub uses: Vec<String>,
    /// Each frame's render snapshot is written for it (`snapshot = "none"`
    /// says no).
    pub reads_snapshot: bool,
    /// The helper program; `None` when the kit has none for this computer.
    pub helper: Option<PathBuf>,
    pub timeout: Duration,
    pub cancel_grace: Duration,
    /// Kept between renders for the kit's own use (`OPERANDI_KIT_CACHE`).
    pub cache_dir: PathBuf,
    /// More environment for its helper: the Hydra kit gets other kits'
    /// Hydra plug-ins this way (`kit_hydra::helper_env`).
    pub env: Vec<(String, String)>,
    /// Its helper runs live sessions (`live = true`): the Preview window
    /// draws with it.
    pub live: bool,
    /// The helper asks to receive surfaces before displacement and handle it itself.
    pub renderer_displacement: bool,
}

/// The Render item's rows a renderer may say it doesn't use (`ignores`).
pub const IGNORABLE_ROWS: &[&str] = &["samples"];
/// Transparent Background, as a renderer names it in `uses`.
pub const TRANSPARENT_BACKGROUND: &str = "transparent_background";
/// A light's Shadow Color, as a renderer names it in `uses`.
pub const SHADOW_COLOR: &str = "shadow_color";
/// Rows a renderer may say it uses (`uses`): Cycles' own ones on the Render
/// item, and light rows Cycles has no use for. The snapshot carries each
/// one's value whether or not it does.
pub const USABLE_ROWS: &[&str] = &[SHADOW_COLOR, TRANSPARENT_BACKGROUND];

impl KitRenderer {
    /// Whether this frame is one somebody watches ([`PREVIEWS_ENV`]).
    pub fn wants_previews(&self) -> bool {
        let hint = self.env.iter().rev().find(|(key, _)| key == PREVIEWS_ENV);
        hint.is_some_and(|(_, value)| value == "1")
    }

    /// Whether it says it doesn't use the Render item's `row`.
    pub fn ignores(&self, row: &str) -> bool {
        self.ignores.iter().any(|r| r == row)
    }

    /// Whether it says it uses `row`, one of [`USABLE_ROWS`].
    pub fn uses(&self, row: &str) -> bool {
        self.uses.iter().any(|r| r == row)
    }

    /// What the Renderer choice shows.
    pub fn choice_label(&self) -> String {
        if self.runnable() {
            self.label.clone()
        } else {
            format!("{} (not available on this computer)", self.label)
        }
    }

    /// Whether Render can run it here.
    pub fn runnable(&self) -> bool {
        (self.helper.is_some() || self.command.is_some()) && self.unavailable.is_none()
    }

    /// The setting with `key`, if it declares one.
    pub fn setting(&self, key: &str) -> Option<&RendererSetting> {
        self.settings.iter().find(|s| s.key == key)
    }
}

static RENDERERS: RwLock<Vec<KitRenderer>> = RwLock::new(Vec::new());

/// Replace the table of kit renderers. Choices a kit gave a setting while
/// it runs stay while the setting does.
pub fn set_kit_renderers(mut renderers: Vec<KitRenderer>) {
    let mut table = RENDERERS.write().unwrap_or_else(|e| e.into_inner());
    super::renderer_choices::keep(&mut renderers);
    *table = renderers;
}

/// Changes the kit renderer `id` in the table; `None` when it isn't there.
pub(super) fn change<R>(id: &str, change: impl FnOnce(&mut KitRenderer) -> R) -> Option<R> {
    let mut table = RENDERERS.write().unwrap_or_else(|e| e.into_inner());
    table.iter_mut().find(|r| r.id == id).map(change)
}

/// The kit renderers now in the table.
pub fn kit_renderers() -> Vec<KitRenderer> {
    RENDERERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The kit renderer with full id `id`, if a kit that's on has it.
pub fn renderer(id: &str) -> Option<KitRenderer> {
    RENDERERS
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .find(|r| r.id == id)
        .cloned()
}

/// A renderer's label: the built-in's or the kit's, else the id itself.
pub fn label_of(id: &str) -> String {
    if let Some((_, label)) = BUILT_IN.iter().find(|(b, _)| *b == id) {
        return (*label).into();
    }
    renderer(id).map_or_else(|| id.to_owned(), |r| r.label)
}

/// What the Render item is called while `id` renders the scene: "Render"
/// for a built-in renderer or one that isn't installed, else the kit
/// renderer's own name ("Octane Renderer").
pub fn render_item_name(id: &str) -> String {
    const NAME: &str = "Render";
    let Some(label) = renderer(id).map(|r| r.label) else {
        return NAME.into();
    };
    let label = label.trim();
    let named = label
        .rsplit(' ')
        .next()
        .is_some_and(|last| ["render", "renderer"].contains(&last.to_lowercase().as_str()));
    if named {
        label.to_owned()
    } else {
        format!("{label} Renderer")
    }
}

/// One entry of the Renderer choice.
#[derive(Clone, Debug, PartialEq)]
pub struct Choice {
    pub id: String,
    pub label: String,
    /// The kit it comes from; `None` for built-ins and missing ones.
    pub kit: Option<String>,
    /// Render can run it on this computer.
    pub available: bool,
    /// What it makes.
    pub outputs: Vec<String>,
    /// The scene names it but no kit that's on has it (shown red, UIC-221).
    pub missing: bool,
}

/// The Renderer choice's entries: built-ins, then the kits' renderers in
/// table order, then `current` marked missing if it is neither.
pub fn choices(current: &str) -> Vec<Choice> {
    let mut out: Vec<Choice> = BUILT_IN
        .iter()
        .map(|(id, label)| Choice {
            id: (*id).into(),
            label: (*label).into(),
            kit: None,
            available: true,
            outputs: crate::render_snapshot::OUTPUT_NAMES
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
            missing: false,
        })
        .collect();
    out.extend(kit_renderers().into_iter().map(|r| Choice {
        label: r.choice_label(),
        available: r.runnable(),
        id: r.id,
        kit: Some(r.kit_id),
        outputs: r.outputs,
        missing: false,
    }));
    if !out.iter().any(|c| c.id == current) {
        out.push(Choice {
            id: current.into(),
            label: format!("{current} (missing)"),
            kit: None,
            available: false,
            outputs: Vec::new(),
            missing: true,
        });
    }
    out
}

/// Whether a scene's renderer can render now; the refusal says why.
pub fn check(id: &str) -> Result<()> {
    if is_built_in(id) {
        return Ok(());
    }
    let Some(r) = renderer(id) else {
        return Err(format!(
            "This scene renders with {id}, from a kit that isn't installed or is turned off. Turn the kit on, or pick another renderer."
        ));
    };
    if r.helper.is_none() && r.command.is_none() {
        return Err(format!("{} has no helper for {}", r.label, this_platform()));
    }
    if let Some(why) = &r.unavailable {
        return Err(format!("{} can't run on this computer: {why}", r.label));
    }
    Ok(())
}

/// What loading the kits' renderers found.
#[derive(Debug, Default)]
pub struct LoadReport {
    pub renderers: Vec<KitRenderer>,
    /// One line per renderer left out or not runnable here.
    pub problems: Vec<String>,
}

/// The renderers of every kit in `kits` that `state` has on. `cache_root`
/// holds each kit's cache folder (`<cache_root>/<kit id>`). Doesn't touch
/// the table: pass the result to [`set_kit_renderers`].
pub fn load(kits: &[FoundKit], state: &KitState, cache_root: &Path) -> LoadReport {
    let platform = this_platform();
    let mut report = LoadReport::default();
    let hydra = crate::kits::kit_hydra::helper_env(kits, state);
    report.problems.extend(hydra.problems);
    for found in kits {
        let id = found.id();
        if !state.is_on(found) {
            continue;
        }
        // A broken manifest is already reported by the importers' load.
        let Ok(manifest) = &found.manifest else {
            continue;
        };
        for decl in &manifest.renderers {
            let full = format!("{id}.{}", decl.name);
            let helper = match decl.helper_for(&platform) {
                None => None,
                Some(rel) => {
                    let path = found.dir.join(rel);
                    if path.is_file() {
                        Some(path)
                    } else {
                        report
                            .problems
                            .push(format!("Kit {id}: helper {rel} is missing"));
                        None
                    }
                }
            };
            let settings = decl.declared_settings();
            let declared = KitRenderer {
                id: full,
                name: decl.name.clone(),
                buttons: usable_buttons(decl.buttons.clone(), &settings),
                settings,
                unavailable: None,
                kit_id: id.clone(),
                kit_name: manifest.kit.name.clone(),
                kit_dir: found.dir.clone(),
                label: decl.label.clone(),
                outputs: decl.output_names(),
                command: decl.command.clone(),
                live_command: decl.live_command.clone(),
                ignores: decl.ignores.clone(),
                uses: decl.uses.clone(),
                reads_snapshot: decl.snapshot != "none",
                helper,
                timeout: Duration::from_secs(decl.timeout_seconds),
                cancel_grace: Duration::from_secs(decl.cancel_grace_seconds),
                cache_dir: cache_root.join(&id),
                env: if id == crate::kits::kit_hydra::HOST_KIT {
                    hydra.env.clone()
                } else {
                    Vec::new()
                },
                live: decl.live || decl.live_command.is_some(),
                renderer_displacement: false,
            };
            if !decl.discover || declared.helper.is_none() {
                report.renderers.push(declared);
                continue;
            }
            match discover(&declared) {
                Ok(listed) => {
                    for mut r in listed {
                        // The manifest's lines were checked with it.
                        r.buttons.retain(|b| {
                            let what = format!("its helper's button \"{}\"", b.label);
                            let checked = manifest.check_line(&b.command, &what);
                            let bad = checked.map_err(|why| format!("Kit {id}: {why}"));
                            report.problems.extend(bad.clone().err());
                            bad.is_ok()
                        });
                        if report.renderers.iter().any(|o| o.id == r.id) {
                            report
                                .problems
                                .push(format!("Kit {id}: its helper lists {} twice", r.name));
                        } else {
                            report.renderers.push(r);
                        }
                    }
                }
                // The manifest's own entry stands in.
                Err(e) => {
                    report.problems.push(format!("Kit {id}: {e}"));
                    report.renderers.push(declared);
                }
            }
        }
    }
    report
}

/// On list, the host can request intermediate pictures per frame. On
/// render, the interactive Render window would like to receive them.
pub const PREVIEWS_ENV: &str = "OPERANDI_RENDER_PREVIEWS";

/// The list file a helper's `list` is kept in, in the kit's cache folder.
const LIST_CACHE: &str = "renderers-list.json";
/// Longest `<helper> list` may take.
const LIST_TIMEOUT: Duration = Duration::from_secs(60);

/// One renderer as `<helper> list` prints it.
#[derive(Clone, Debug, serde::Deserialize)]
struct Listed {
    #[serde(default)]
    renderer_displacement: bool,
    name: String,
    label: String,
    #[serde(default = "listed_supported")]
    supported: bool,
    #[serde(default)]
    reason: Option<String>,
    /// Each read on its own, so one of a kind Operandi can't edit is
    /// left out rather than refusing the list.
    #[serde(default)]
    settings: Vec<serde_json::Value>,
    /// Read as the settings are.
    #[serde(default)]
    buttons: Vec<serde_json::Value>,
    #[serde(default)]
    outputs: Vec<String>,
    /// Words this Operandi doesn't know do nothing.
    #[serde(default)]
    ignores: Vec<String>,
    #[serde(default)]
    uses: Vec<String>,
}
fn listed_supported() -> bool {
    true
}

#[derive(serde::Deserialize)]
struct ListDoc {
    renderers: Vec<Listed>,
}

/// What changes when the helper or the plug-ins beside it do: the
/// helper's and the kit's `usd-plugins` / `plugins` folders' sizes and
/// modification times, and the extra environment (other kits' Hydra
/// plug-ins, which come and go as those kits turn on and off).
fn list_fingerprint(r: &KitRenderer, helper: &Path) -> String {
    let stamp = |p: &Path| {
        std::fs::metadata(p).ok().map(|m| {
            let t = m
                .modified()
                .ok()
                .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            format!("{}:{t}", m.len())
        })
    };
    // Helpers may choose a different settings default when the host
    // can ask for intermediate pictures only on interactive renders.
    let mut parts = vec![
        format!("{PREVIEWS_ENV}=1"),
        stamp(helper).unwrap_or_default(),
    ];
    for folder in ["usd-plugins", "plugins"] {
        if let Some(s) = stamp(&r.kit_dir.join(folder)) {
            parts.push(format!("{folder}={s}"));
        }
    }
    for (key, value) in &r.env {
        parts.push(format!("{key}={value}"));
        for path in std::env::split_paths(value) {
            parts.push(stamp(&path).unwrap_or_default());
        }
    }
    parts.join(";")
}

/// The renderers a `discover` helper lists (`<helper> list`, helper
/// protocol 2): each becomes `<kit id>.<listed name>`, sharing the
/// manifest entry's helper, time limits and cache. The list is kept in
/// the kit's cache folder and read again only when the helper or its
/// plug-ins change, so starting Operandi doesn't wait for it.
pub fn discover(declared: &KitRenderer) -> Result<Vec<KitRenderer>> {
    let helper = declared
        .helper
        .as_ref()
        .ok_or_else(|| format!("{} has no helper for {}", declared.label, this_platform()))?;
    let fingerprint = list_fingerprint(declared, helper);
    let cache = declared.cache_dir.join(LIST_CACHE);
    let cached = std::fs::read_to_string(&cache)
        .ok()
        .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok())
        .filter(|v| v["fingerprint"] == fingerprint.as_str())
        .map(|v| v["list"].to_string());
    let text = match cached {
        Some(text) => text,
        None => {
            let text = run_list(declared, helper)?;
            let _ = std::fs::create_dir_all(&declared.cache_dir);
            if let Ok(list) = serde_json::from_str::<serde_json::Value>(&text) {
                let doc = serde_json::json!({ "fingerprint": fingerprint, "list": list });
                let _ = std::fs::write(&cache, doc.to_string());
            }
            text
        }
    };
    parse_list(declared, &text)
}

/// Run `<helper> list` and return what it printed.
fn run_list(declared: &KitRenderer, helper: &Path) -> Result<String> {
    let mut child = super::no_console::no_console_window(&mut Command::new(helper))
        .arg("list")
        .current_dir(&declared.kit_dir)
        .env("OPERANDI_KIT_PROTOCOL", HELPER_PROTOCOL.to_string())
        .env("OPERANDI_KIT_DIR", &declared.kit_dir)
        .env(PREVIEWS_ENV, "1")
        .env("OPERANDI_KIT_CACHE", &declared.cache_dir)
        .envs(declared.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .start_helper()
        .map_err(|e| format!("can't run its helper's list: {e}"))?;
    let started = Instant::now();
    loop {
        if child.try_wait().map_err(|e| e.to_string())?.is_some() {
            break;
        }
        if started.elapsed() >= LIST_TIMEOUT {
            let _ = child.kill();
            let _ = child.wait();
            return Err(format!(
                "its helper's list took longer than {} s",
                LIST_TIMEOUT.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let out = child
        .wait_with_output()
        .map_err(|e| format!("its helper's list: {e}"))?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        let last = stderr.lines().rev().find(|l| !l.trim().is_empty());
        return Err(format!(
            "its helper's list failed{}",
            last.map_or_else(String::new, |l| format!(": {l}"))
        ));
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The renderers in a `list` document. Bad entries are refused with the
/// reason; unknown output names and settings of unknown kinds are left
/// out.
fn parse_list(declared: &KitRenderer, text: &str) -> Result<Vec<KitRenderer>> {
    let doc: ListDoc = serde_json::from_str(text.trim())
        .map_err(|e| format!("its helper's list isn't readable: {e}"))?;
    if doc.renderers.is_empty() {
        return Err("its helper lists no renderers".into());
    }
    let mut out = Vec::new();
    for l in doc.renderers {
        let id = format!("{}.{}", declared.kit_id, l.name);
        check_id(&id)
            .map_err(|_| format!("its helper lists a bad renderer name \"{}\"", l.name))?;
        let mut outputs = vec!["combined".to_owned()];
        for o in l.outputs {
            if crate::render_snapshot::OUTPUT_NAMES.contains(&o.as_str()) && !outputs.contains(&o) {
                outputs.push(o);
            }
        }
        let settings = super::renderer_setting::from_list(l.settings);
        let buttons = l.buttons.into_iter();
        let buttons = buttons.filter_map(|b| serde_json::from_value(b).ok());
        out.push(KitRenderer {
            id,
            name: l.name,
            renderer_displacement: l.renderer_displacement,
            label: l.label,
            buttons: usable_buttons(buttons.collect(), &settings),
            settings,
            unavailable: (!l.supported).then(|| {
                l.reason
                    .unwrap_or_else(|| "its helper says it isn't supported here".into())
            }),
            outputs,
            ignores: if l.ignores.is_empty() {
                declared.ignores.clone()
            } else {
                l.ignores
            },
            uses: if l.uses.is_empty() {
                declared.uses.clone()
            } else {
                l.uses
            },
            ..declared.clone()
        });
    }
    Ok(out)
}

/// A line a helper printed that Operandi reads.
#[derive(Clone, Debug, PartialEq)]
pub enum HelperLine {
    /// `note: <text>`: shown with the render's notes.
    Note(String),
    /// `progress: <0..1>`.
    Progress(f32),
    /// `status: <text>`: the render window's status line.
    Status(String),
    /// `picture: <output name>`: that output is written and complete.
    Picture(String),
    /// `partial: <file>`: an in-progress `combined` picture, a file in the
    /// output folder (a plain name, as `combined.exr` is), the full
    /// frame's size. The Render window shows it while the frame renders.
    Partial(String),
    /// `tiles: x,y,w,h;x,y,w,h`: the areas being worked on now, in pixels
    /// from the frame's top-left; `tiles:` alone clears them. The Render
    /// window outlines them.
    Tiles(Vec<[u32; 4]>),
}

/// Most tiles one `tiles:` line may name; a longer line is ignored.
pub const MAX_TILES: usize = 256;

/// A `partial:` file name: one plain name inside the output folder.
fn partial_name(name: &str) -> Option<String> {
    let plain = !name.is_empty()
        && !name.starts_with('.')
        && !name.contains(['/', '\\', ':'])
        && Path::new(name).components().count() == 1;
    plain.then(|| name.to_owned())
}

/// A `tiles:` line's rectangles; `None` when any is malformed.
fn parse_tiles(text: &str) -> Option<Vec<[u32; 4]>> {
    let tiles: Option<Vec<[u32; 4]>> = text
        .split(';')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .map(|t| {
            let n: Vec<u32> = t
                .split(',')
                .map(|v| v.trim().parse().ok())
                .collect::<Option<_>>()?;
            match n[..] {
                [x, y, w, h] if w > 0 && h > 0 => Some([x, y, w, h]),
                _ => None,
            }
        })
        .collect();
    tiles.filter(|t| t.len() <= MAX_TILES)
}

/// Read one stdout line; `None` for lines Operandi ignores.
pub fn parse_line(line: &str) -> Option<HelperLine> {
    let (key, rest) = line.split_once(':')?;
    let rest = rest.trim();
    match key.trim() {
        "note" if !rest.is_empty() => Some(HelperLine::Note(rest.into())),
        "progress" => rest
            .parse::<f32>()
            .ok()
            .filter(|p| p.is_finite())
            .map(|p| HelperLine::Progress(p.clamp(0.0, 1.0))),
        "status" => Some(HelperLine::Status(rest.into())),
        "picture" if !rest.is_empty() => Some(HelperLine::Picture(rest.into())),
        "partial" => partial_name(rest).map(HelperLine::Partial),
        "tiles" => parse_tiles(rest).map(HelperLine::Tiles),
        _ => None,
    }
}

/// What a finished helper run left.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameRun {
    /// The `combined` picture (`.exr` or `.png`).
    pub combined: PathBuf,
    /// The other outputs written: name and file, in the order asked for.
    pub outputs: Vec<(String, PathBuf)>,
    /// Asked-for outputs the helper didn't write.
    pub missing: Vec<String>,
    /// `note:` lines, in order.
    pub notes: Vec<String>,
    /// The render was cancelled; the pictures are what it had by then.
    pub cancelled: bool,
}

/// Most stderr lines shown when a frame fails.
const ERROR_LINES: usize = 5;

/// How long a finished helper's last output lines may take to arrive
/// through the reader thread (they normally arrive within milliseconds).
const LAST_LINES_WAIT: Duration = Duration::from_secs(2);

/// Run one frame (helper protocol 2): the helper reads `snapshot` and
/// writes into `output` (new and empty), whose `outputs` are those the
/// snapshot asks for. `cancelled` is polled; once it is true the helper
/// gets [`KitRenderer::cancel_grace`] to write what it has and exit after
/// `.cancel` appears, then is stopped. `line` receives each line the
/// helper reports, as it comes.
pub fn run_frame(
    renderer: &KitRenderer,
    snapshot: &Path,
    output: &Path,
    frame: i64,
    outputs: &[String],
    cancelled: &dyn Fn() -> bool,
    line: &mut dyn FnMut(&HelperLine),
) -> Result<FrameRun> {
    let who = &renderer.label;
    let helper = renderer
        .helper
        .as_ref()
        .ok_or_else(|| format!("{who} has no helper for {}", this_platform()))?;
    std::fs::create_dir_all(&renderer.cache_dir).map_err(|e| {
        format!(
            "{who}: can't make its cache folder {}: {e}",
            renderer.cache_dir.display()
        )
    })?;
    let err_log = output.with_extension("stderr.txt");
    let stderr = std::fs::File::create(&err_log).map_err(|e| format!("{who}: can't start: {e}"))?;
    let snapshot = std::path::absolute(snapshot).map_err(|e| e.to_string())?;
    let output_abs = std::path::absolute(output).map_err(|e| e.to_string())?;
    let mut child = super::no_console::no_console_window(&mut Command::new(helper))
        .arg("render")
        .arg(&snapshot)
        .arg(&output_abs)
        .current_dir(&renderer.kit_dir)
        .env("OPERANDI_KIT_PROTOCOL", HELPER_PROTOCOL.to_string())
        .env("OPERANDI_KIT_DIR", &renderer.kit_dir)
        .env("OPERANDI_RENDER_FRAME", frame.to_string())
        // The interactive job overrides this in its own helper environment.
        .env(PREVIEWS_ENV, "0")
        .env("OPERANDI_KIT_CACHE", &renderer.cache_dir)
        .env(RENDERER_ENV, &renderer.name)
        .envs(renderer.env.iter().map(|(k, v)| (k, v)))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(stderr)
        .start_helper()
        .map_err(|e| format!("{who}: can't start its helper program: {e}"))?;
    // Stdout lines come over a channel, so a quiet helper never blocks the
    // cancel and time-limit checks.
    let (tx, rx) = std::sync::mpsc::channel::<String>();
    if let Some(out) = child.stdout.take() {
        std::thread::spawn(move || {
            for l in std::io::BufReader::new(out).lines().map_while(|l| l.ok()) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
    }
    let mut notes = Vec::new();
    let mut take_line = |text: String, notes: &mut Vec<String>| {
        if let Some(l) = parse_line(&text) {
            if let HelperLine::Note(n) = &l {
                notes.push(n.clone());
            }
            line(&l);
        }
    };
    let started = Instant::now();
    let mut cancel_at: Option<Instant> = None;
    let status = loop {
        while let Ok(text) = rx.try_recv() {
            take_line(text, &mut notes);
        }
        if let Some(status) = child.try_wait().map_err(|e| e.to_string())? {
            break Some(status);
        }
        if cancel_at.is_none() && cancelled() {
            let _ = std::fs::write(output.join(CANCEL_FILE), b"");
            cancel_at = Some(Instant::now());
        }
        if let Some(at) = cancel_at
            && at.elapsed() >= renderer.cancel_grace
        {
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        if cancel_at.is_none() && started.elapsed() >= renderer.timeout {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&err_log);
            return Err(format!(
                "{who}: the frame took longer than {} s and was stopped",
                renderer.timeout.as_secs()
            ));
        }
        std::thread::sleep(Duration::from_millis(15));
    };
    // The last lines, printed just before the helper exited: the reader
    // thread may still be passing them on, so take lines until it closes
    // the channel at the end of the helper's output (a fixed short sleep
    // lost them on busy machines). A helper's own child that keeps the
    // output open can't hold the frame past LAST_LINES_WAIT.
    let last_until = Instant::now() + LAST_LINES_WAIT;
    while let Ok(text) = rx.recv_timeout(last_until.saturating_duration_since(Instant::now())) {
        take_line(text, &mut notes);
    }
    let stderr = std::fs::read_to_string(&err_log).unwrap_or_default();
    let _ = std::fs::remove_file(&err_log);
    let cancelled = cancel_at.is_some();
    let failed = match status {
        Some(s) if !s.success() => Some(
            s.code()
                .map_or_else(|| "it crashed".to_owned(), |c| format!("exit code {c}")),
        ),
        _ => None,
    };
    if let Some(code) = failed.filter(|_| !cancelled) {
        let lines: Vec<&str> = stderr.lines().filter(|l| !l.trim().is_empty()).collect();
        let tail = lines[lines.len().saturating_sub(ERROR_LINES)..].join("\n");
        return Err(if tail.is_empty() {
            format!("{who}: the helper failed ({code})")
        } else {
            format!("{who}: the helper failed ({code}):\n{tail}")
        });
    }
    pictures_of(who, output, outputs, notes, cancelled)
}

/// What a frame left in `output`, whoever rendered it.
pub(super) fn pictures_of(
    who: &str,
    output: &Path,
    outputs: &[String],
    notes: Vec<String>,
    cancelled: bool,
) -> Result<FrameRun> {
    let combined = ["combined.exr", "combined.png"]
        .iter()
        .map(|f| output.join(f))
        .find(|p| p.is_file());
    let Some(combined) = combined else {
        return Err(if cancelled {
            format!("{who}: cancelled before anything was rendered")
        } else {
            format!("{who}: it finished but wrote no combined picture")
        });
    };
    let mut written = Vec::new();
    let mut missing = Vec::new();
    for name in outputs.iter().filter(|n| *n != "combined") {
        let file = output.join(format!("{name}.exr"));
        if file.is_file() {
            written.push((name.clone(), file));
        } else {
            missing.push(name.clone());
        }
    }
    Ok(FrameRun {
        combined,
        outputs: written,
        missing,
        notes,
        cancelled,
    })
}

/// Keep the snapshot and output folders after a render (`KEEP_ENV`).
pub fn keep_folders() -> bool {
    std::env::var(KEEP_ENV).is_ok_and(|v| v == "1")
}
