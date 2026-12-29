//! Preflight API 4 packages without executing their contents.
mod wheel;

use super::kit_contract::KitContract;
use super::kit_driver_package::{self, DriverContribution};
use super::kit_get::sha256_hex;
use super::kit_manifest::{
    ItemKindDecl, KitInfo, KitManifest, MANIFEST_FILE, check_inside, check_item_decls,
    this_platform,
};
use super::kit_partial::{self, Partial};
use crate::Result;
use crate::interchange::zip::Entry;
use operandi_kit_api::MANIFEST_API;
use operandi_kit_api::capability::Catalog;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Read;
use std::path::{Path, PathBuf};

/// A bound on the copied package, including lock and executable files.
pub(crate) const MAX_PACKAGE_BYTES: u64 = 128 * 1024 * 1024;
const MAX_FILES: usize = 4096;
const MAX_MANIFEST_BYTES: u64 = 64 * 1024;

pub const ECHO_CAPABILITY: &str = "fixture.echo@1";
/// What a kit whose `[[item]]`s draw themselves must require.
pub const ITEM_DRAW_CAPABILITY: &str = "item.draw@1";
/// Whole meshes, for a kit's program. A `[[meshop]]` that returns one says
/// so itself, so a kit needn't require it.
pub const MESH_CAPABILITY: &str = "mesh.packet@1";
pub const LOCK_FILE: &str = "runtime.lock";

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum EntryPoint {
    /// No `[runtime]`, and nothing in the manifest that needs one: every
    /// part is data or a helper program, so no worker starts.
    None,
    Echo,
    Python {
        path: String,
        tag: String,
    },
    Native {
        path: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Runtime {
    python: Option<String>,
    #[serde(default)]
    native: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Lock {
    target: String,
    python_tag: Option<String>,
    file: Vec<LockedFile>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LockedFile {
    path: String,
    sha256: String,
    version: String,
    licence: String,
}

/// Initial interactive contributions supplied by a reviewed Python worker.
#[derive(Clone, Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Interaction {
    pub tool: Option<String>,
    pub widget: Option<String>,
    #[serde(default)]
    pub events: bool,
}

impl Interaction {
    fn is_empty(&self) -> bool {
        self.tool.is_none() && self.widget.is_none() && !self.events
    }

    fn check(&self) -> Result<()> {
        for label in [&self.tool, &self.widget].into_iter().flatten() {
            if label.trim().is_empty() || label.len() > 128 || label.chars().any(char::is_control) {
                return Err(
                    "Kit interaction labels must contain 1–128 bytes of display text".into(),
                );
            }
        }
        Ok(())
    }
}

pub struct WorkerPackage {
    pub manifest: KitManifest,
    pub entry: EntryPoint,
    pub digest: String,
    pub interaction: Interaction,
    contract: KitContract,
    drivers: Vec<DriverContribution>,
    items: Vec<ItemKindDecl>,
    files: Vec<Entry>,
    wheels: Vec<wheel::Wheel>,
    /// What [`Self::read_installed`] left out, a sentence each.
    pub problems: Vec<String>,
}

impl WorkerPackage {
    /// Read and check the kit in `dir`: any mistake is an error.
    pub fn read(dir: &Path) -> Result<Self> {
        Self::from_files(read_worker_folder(dir)?)
    }

    /// Read an installed kit, leaving out the commands, panels and other
    /// interface parts with a mistake (`kit_partial.rs`).
    pub fn read_installed(dir: &Path) -> Result<Self> {
        Self::from_files_with(read_worker_folder(dir)?, |kit, parts| {
            kit_partial::read(parts, |parts| KitManifest::with_parts(kit, parts))
        })
    }

    pub fn bytes(&self, entry: &str) -> Option<&[u8]> {
        self.files
            .iter()
            .find(|(name, ..)| name == entry)
            .map(|(_, bytes, _)| bytes.as_slice())
    }

    pub fn payload_paths(&self) -> impl Iterator<Item = &str> {
        self.files
            .iter()
            .map(|(name, ..)| name.as_str())
            .filter(|name| !matches!(*name, MANIFEST_FILE | LOCK_FILE))
    }

    pub fn dependencies(&self) -> impl Iterator<Item = (&str, Option<&str>)> {
        self.wheels
            .iter()
            .map(|wheel| (wheel.name.as_str(), wheel.platform.as_deref()))
    }

    pub fn contract(&self) -> &KitContract {
        &self.contract
    }

    pub fn drivers(&self) -> &[DriverContribution] {
        &self.drivers
    }

    /// The kit's `[[item]]` kinds, registered while its worker is enabled.
    pub fn items(&self) -> &[ItemKindDecl] {
        &self.items
    }

    pub fn negotiate(&self, offered: &Catalog) -> Result<Catalog> {
        self.contract.negotiate(offered)
    }

    pub(super) fn into_parts(self) -> (KitManifest, Vec<Entry>) {
        (self.manifest, self.files)
    }

    pub(super) fn from_files(files: Vec<Entry>) -> Result<Self> {
        Self::from_files_with(files, |kit, parts| {
            Ok(Partial {
                manifest: KitManifest::with_parts(kit, parts)?,
                problems: Vec::new(),
            })
        })
    }

    /// `read_parts` reads the tables shared with API 1-3.
    fn from_files_with(
        mut files: Vec<Entry>,
        read_parts: impl FnOnce(&KitInfo, toml::Table) -> Result<Partial>,
    ) -> Result<Self> {
        files.sort_by(|a, b| a.0.cmp(&b.0));
        validate_entries(&files)?;
        let manifest_text = text(&files, MANIFEST_FILE)?;
        if manifest_text.len() as u64 > MAX_MANIFEST_BYTES {
            return Err("Worker manifest is too large".into());
        }
        let mut table: toml::Table = toml::from_str(manifest_text).map_err(|e| e.to_string())?;
        let runtime: Option<Runtime> = take(&mut table, "runtime")?;
        let interaction: Interaction = take(&mut table, "interaction")?.unwrap_or_default();
        interaction.check()?;
        let drivers: Vec<DriverContribution> =
            take(&mut table, "channel_driver")?.unwrap_or_default();
        let items: Vec<ItemKindDecl> = take(&mut table, "item")?.unwrap_or_default();
        let parts = take_parts(&mut table)?;
        let contract = KitContract::parse(&toml::to_string(&table).map_err(|e| e.to_string())?)?;
        let needs_worker = !interaction.is_empty()
            || !drivers.is_empty()
            || !contract.meshops.is_empty()
            || !contract.tools.is_empty()
            || !contract.falloffs.is_empty()
            || !contract.selection_ops.is_empty()
            || contract.asks_capabilities()
            || items.iter().any(|item| item.draw.is_some())
            || has_callback_command(&parts);
        let (entry, wheels) = entry_point(runtime, needs_worker, &files)?;
        kit_driver_package::check(&contract.kit.id, &entry, &drivers)?;
        check_items(&entry, &items)?;
        let Partial { manifest, problems } = read_parts(&contract.kit, parts)?;
        if !matches!(entry, EntryPoint::Python { .. })
            && manifest.commands.iter().any(|c| c.callback.is_some())
        {
            return Err("[[command]] callback needs a Python [runtime]".into());
        }
        // A compiled kit's tools are functions of the mesh (`evaluate`,
        // operandi_kit_v4.h); hearing clicks has no C interface yet.
        if !matches!(entry, EntryPoint::Python { .. })
            && contract.tools.iter().any(|tool| tool.events.is_some())
        {
            return Err("[[tool]] events needs a Python [runtime] for now".into());
        }
        if !matches!(entry, EntryPoint::Python { .. }) && !contract.falloffs.is_empty() {
            return Err("[[falloff]] weights needs a Python [runtime] for now".into());
        }
        if !matches!(entry, EntryPoint::Python { .. }) && !contract.selection_ops.is_empty() {
            return Err("[[selection_op]] callback needs a Python [runtime] for now".into());
        }
        if interaction.widget.is_some() {
            check_widget_id(&manifest)?;
        }
        let digest = package_digest(&files);
        Ok(Self {
            manifest,
            entry,
            digest,
            interaction,
            contract,
            drivers,
            items,
            files,
            wheels,
            problems,
        })
    }
}

/// The tables an API 4 manifest shares with API 1-3: the same fields, checks
/// and loaders ([`KitManifest::with_parts`]). They need no worker. The other
/// tables (`[runtime]`, `[interaction]`, `[[meshop]]`, `[[tool]]`, `[[falloff]]`,
/// `[[selection_op]]`, `[[item]]`, `[[channel_driver]]`) are API 4's own.
const SHARED_TABLES: [&str; 13] = [
    "importer",
    "command",
    "permissions",
    "menu",
    "panel",
    "view",
    "renderer",
    "hydra",
    "material",
    "form",
    "keymap",
    "properties",
    "setting",
];

/// Whether a `[[command]]` names a function of the kit's program.
fn has_callback_command(parts: &toml::Table) -> bool {
    let commands = parts.get("command").and_then(toml::Value::as_array);
    commands.is_some_and(|all| all.iter().any(|c| c.get("callback").is_some()))
}

/// Moves the shared tables out of `table`.
fn take_parts(table: &mut toml::Table) -> Result<toml::Table> {
    if table.contains_key("python") {
        return Err(
            "API 4 kits have no [python] part: their Python runs in a worker, named by [runtime]"
                .into(),
        );
    }
    Ok(SHARED_TABLES
        .into_iter()
        .filter_map(|name| Some((name.to_owned(), table.remove(name)?)))
        .collect())
}

/// The panel and view an `[interaction]` widget shows in.
pub const WIDGET_ID: &str = "profile";

fn check_widget_id(manifest: &KitManifest) -> Result<()> {
    let taken = manifest.panels.iter().any(|p| p.id == WIDGET_ID)
        || manifest.views.iter().any(|v| v.id == WIDGET_ID);
    if taken {
        return Err(format!(
            "\"{WIDGET_ID}\" is the [interaction] widget's own panel and view; give this one another id"
        ));
    }
    Ok(())
}

/// API 4 `[[item]]`s: the API 3 checks, and a drawing callback only with a
/// Python worker (native item drawings need table slots not published yet).
fn check_items(entry: &EntryPoint, items: &[ItemKindDecl]) -> Result<()> {
    check_item_decls(items)?;
    for item in items {
        match &item.draw {
            Some(callback) if !is_identifier(callback) => {
                return Err(format!(
                    "Item kind {}: draw must name a worker callback",
                    item.name
                ));
            }
            Some(_) if !matches!(entry, EntryPoint::Python { .. }) => {
                return Err(format!(
                    "Item kind {}: item drawings need a Python worker for now",
                    item.name
                ));
            }
            None if item.draw_time => {
                return Err(format!(
                    "Item kind {}: draw_time needs a draw callback",
                    item.name
                ));
            }
            _ => {}
        }
    }
    Ok(())
}

fn is_identifier(name: &str) -> bool {
    name.starts_with(|c: char| c == '_' || c.is_ascii_alphabetic())
        && name.bytes().all(|b| b == b'_' || b.is_ascii_alphanumeric())
}

/// Inspect only the manifest to select the API 4 path. The legacy parser
/// keeps its own validation and error messages for all other versions.
pub(super) fn is_worker_manifest(text: &str) -> bool {
    toml::from_str::<toml::Value>(text)
        .ok()
        .and_then(|v| v.get("kit")?.get("api_version")?.as_integer())
        == Some(i64::from(MANIFEST_API))
}

pub fn is_worker_folder(dir: &Path) -> bool {
    read_text_limited(&dir.join(MANIFEST_FILE)).is_ok_and(|text| is_worker_manifest(&text))
}

fn read_text_limited(path: &Path) -> Result<String> {
    let mut text = String::new();
    std::fs::File::open(path)
        .and_then(|file| file.take(MAX_MANIFEST_BYTES + 1).read_to_string(&mut text))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if text.len() as u64 > MAX_MANIFEST_BYTES {
        return Err("Worker manifest is too large".into());
    }
    Ok(text)
}

fn take<T: serde::de::DeserializeOwned>(table: &mut toml::Table, key: &str) -> Result<Option<T>> {
    table
        .remove(key)
        .map(|v| {
            v.try_into()
                .map_err(|e: toml::de::Error| format!("[{key}]: {e}"))
        })
        .transpose()
}

fn text<'a>(files: &'a [Entry], name: &str) -> Result<&'a str> {
    let (_, bytes, _) = files
        .iter()
        .find(|(path, ..)| path == name)
        .ok_or_else(|| format!("Missing {name}"))?;
    std::str::from_utf8(bytes).map_err(|e| format!("{name}: {e}"))
}

fn entry_point(
    runtime: Option<Runtime>,
    needs_worker: bool,
    files: &[Entry],
) -> Result<(EntryPoint, Vec<wheel::Wheel>)> {
    let Some(runtime) = runtime else {
        if !needs_worker {
            return Ok((EntryPoint::None, Vec::new()));
        }
        if files.len() != 1 {
            return Err("The built-in echo fixture must contain only kit.toml".into());
        }
        return Ok((EntryPoint::Echo, Vec::new()));
    };
    let lock: Lock =
        toml::from_str(text(files, LOCK_FILE)?).map_err(|e| format!("{LOCK_FILE}: {e}"))?;
    let target = this_platform();
    if lock.target != target {
        return Err(format!(
            "Runtime needs target {target}; lock is for {}",
            lock.target
        ));
    }
    let entry = match (runtime.python, runtime.native.is_empty(), lock.python_tag) {
        (Some(path), true, Some(tag)) if path.ends_with(".py") && !tag.is_empty() => {
            EntryPoint::Python { path, tag }
        }
        (None, false, None) => EntryPoint::Native {
            path: runtime
                .native
                .get(&target)
                .cloned()
                .ok_or_else(|| format!("No native entry for {target}"))?,
        },
        _ => return Err(
            "[runtime] needs either a Python entry and ABI tag or a native entry for this target"
                .into(),
        ),
    };
    let wheels = verify_lock(files, lock.file, &entry)?;
    Ok((entry, wheels))
}

fn verify_lock(
    files: &[Entry],
    entries: Vec<LockedFile>,
    entry: &EntryPoint,
) -> Result<Vec<wheel::Wheel>> {
    let mut locked = BTreeMap::new();
    for row in entries {
        if row.version.trim().is_empty() || row.licence.trim().is_empty() {
            return Err(format!(
                "{LOCK_FILE}: {} needs a version and licence",
                row.path
            ));
        }
        if locked.insert(row.path.clone(), row).is_some() {
            return Err(format!("{LOCK_FILE}: duplicate path"));
        }
    }
    let mut wheels = Vec::new();
    let mut expanded = MAX_PACKAGE_BYTES;
    for (path, contents, _) in files
        .iter()
        .filter(|(name, ..)| !matches!(name.as_str(), MANIFEST_FILE | LOCK_FILE))
    {
        let row = locked
            .remove(path)
            .ok_or_else(|| format!("{LOCK_FILE}: missing {path}"))?;
        if sha256_hex(contents) != row.sha256 {
            return Err(format!("{LOCK_FILE}: {path} checksum does not match"));
        }
        if path.ends_with(".whl") {
            let EntryPoint::Python { tag, .. } = entry else {
                return Err(format!("{path}: wheels require a Python runtime"));
            };
            let wheel = wheel::verify(path, contents, &row.version, tag, expanded)?;
            expanded -= wheel
                .entries
                .iter()
                .map(|(_, bytes, _)| bytes.len() as u64)
                .sum::<u64>();
            wheels.push(wheel);
        }
    }
    if let Some(path) = locked.keys().next() {
        return Err(format!("{LOCK_FILE}: missing file {path}"));
    }
    let path = match entry {
        EntryPoint::None | EntryPoint::Echo => return Ok(Vec::new()),
        EntryPoint::Native { path } | EntryPoint::Python { path, .. } => path,
    };
    if !files.iter().any(|(file, ..)| file == path)
        || matches!(path.as_str(), MANIFEST_FILE | LOCK_FILE)
    {
        return Err(format!("Missing runtime entry {path}"));
    }
    check_wheel_collisions(&wheels)?;
    Ok(wheels)
}

fn check_wheel_collisions(wheels: &[wheel::Wheel]) -> Result<()> {
    let mut names = BTreeSet::new();
    for wheel in wheels {
        if !names.insert(&wheel.name) {
            return Err(format!("Duplicate wheel dependency {}", wheel.name));
        }
    }
    let mut paths = BTreeSet::new();
    for (path, ..) in wheels.iter().flat_map(|wheel| &wheel.entries) {
        if !paths.insert(path.to_ascii_lowercase()) {
            return Err(format!("Wheel paths collide at {path}"));
        }
    }
    if paths.iter().any(|path| {
        path.match_indices('/')
            .any(|(end, _)| paths.contains(&path[..end]))
    }) {
        return Err("A wheel file blocks a wheel directory".into());
    }
    Ok(())
}

fn validate_entries(files: &[Entry]) -> Result<()> {
    let mut total = 0u64;
    let mut paths = BTreeSet::new();
    for (name, bytes, mode) in files {
        check_inside(name)?;
        if !name.split('/').all(portable_component) {
            return Err(format!("Invalid worker package path {name}"));
        }
        if !paths.insert(name.to_ascii_lowercase()) {
            return Err(format!("Duplicate worker package path {name}"));
        }
        if mode.is_some_and(|m| !matches!(m & 0o170000, 0 | 0o100000)) {
            return Err(format!("Worker package entry {name} is not a regular file"));
        }
        total = total.saturating_add(bytes.len() as u64);
    }
    if files.len() > MAX_FILES || total > MAX_PACKAGE_BYTES {
        return Err("Worker package exceeds file or byte limit".into());
    }
    for path in &paths {
        if path
            .match_indices('/')
            .any(|(end, _)| paths.contains(&path[..end]))
        {
            return Err(format!("File blocks a worker package directory: {path}"));
        }
        if path.ends_with(".pth") {
            return Err(format!("{path}: Python path hooks are unavailable"));
        }
    }
    Ok(())
}

fn portable_component(component: &str) -> bool {
    let stem = component
        .split('.')
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    !component.is_empty()
        && !component.ends_with('.')
        && component
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'_' | b'-'))
        && !matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        && !["com", "lpt"].into_iter().any(|prefix| {
            stem.strip_prefix(prefix)
                .is_some_and(|suffix| suffix.len() == 1 && suffix.as_bytes()[0].is_ascii_digit())
        })
}

fn package_digest(files: &[Entry]) -> String {
    let mut index = Vec::new();
    for (name, bytes, _) in files {
        index.extend_from_slice(name.as_bytes());
        index.push(0);
        index.extend_from_slice(sha256_hex(bytes).as_bytes());
    }
    sha256_hex(&index)
}

pub(super) fn read_worker_folder(dir: &Path) -> Result<Vec<Entry>> {
    if !std::fs::symlink_metadata(dir).is_ok_and(|m| m.is_dir() && !m.file_type().is_symlink()) {
        return Err(format!("{} is not a regular kit folder", dir.display()));
    }
    let mut budget = MAX_PACKAGE_BYTES;
    let mut entries = Vec::new();
    let mut pending = vec![(dir.to_owned(), String::new())];
    let mut count = 0;
    while let Some((folder, prefix)) = pending.pop() {
        for child in std::fs::read_dir(&folder).map_err(|e| format!("{}: {e}", folder.display()))? {
            let child = child.map_err(|e| e.to_string())?;
            let name = child
                .file_name()
                .into_string()
                .map_err(|_| "Invalid worker path encoding")?;
            if super::kit_folder::is_junk(&name) {
                continue;
            }
            count += 1;
            if count > MAX_FILES || !portable_component(&name) {
                return Err(format!("Invalid or excessive worker entries near {name}"));
            }
            let name = format!("{prefix}{name}");
            let kind = child.file_type().map_err(|e| e.to_string())?;
            if kind.is_dir() {
                pending.push((child.path(), format!("{name}/")));
            } else if kind.is_file() {
                entries.push((name, read_limited(child.path(), &mut budget)?, None));
            } else {
                return Err(format!("{name} is not a regular file or directory"));
            }
        }
    }
    Ok(entries)
}

fn read_limited(path: PathBuf, budget: &mut u64) -> Result<Vec<u8>> {
    let mut bytes = Vec::new();
    std::fs::File::open(&path)
        .and_then(|file| file.take(*budget + 1).read_to_end(&mut bytes))
        .map_err(|e| format!("{}: {e}", path.display()))?;
    *budget = budget
        .checked_sub(bytes.len() as u64)
        .ok_or("Worker package exceeds byte limit")?;
    Ok(bytes)
}

/// The worker launches from a private copy of the bytes reviewed by the host.
pub struct WorkerStage {
    directory: tempfile::TempDir,
}

impl WorkerStage {
    pub fn directory(&self) -> &Path {
        self.directory.path()
    }
}

impl WorkerPackage {
    pub fn stage(&self) -> Result<WorkerStage> {
        let directory = tempfile::Builder::new()
            .prefix("operandi-kit-")
            .tempdir()
            .map_err(|e| e.to_string())?;
        write_files(&directory.path().join("kit"), &self.files)?;
        for wheel in &self.wheels {
            write_files(&directory.path().join("deps"), &wheel.entries)?;
        }
        Ok(WorkerStage { directory })
    }
}

pub(super) fn install(kits: &Path, id: &str, files: &[Entry], replace: bool) -> Result<String> {
    std::fs::create_dir_all(kits).map_err(|e| e.to_string())?;
    let staging = tempfile::Builder::new()
        .prefix(".installing-")
        .tempdir_in(kits)
        .map_err(|e| e.to_string())?;
    let new = staging.path().join("new");
    let old = staging.path().join("old");
    let dest = kits.join(id);
    write_files(&new, files)?;
    let lock_path = kits.join(format!(".worker-install-{id}"));
    std::fs::create_dir(&lock_path).map_err(|e| format!("Can't lock installation of {id}: {e}"))?;
    let _guard = InstallLock(lock_path);
    let exists = std::fs::symlink_metadata(&dest).is_ok();
    if exists {
        if !replace {
            return Err(format!("Kit {id} is already installed"));
        }
        std::fs::rename(&dest, &old).map_err(|e| format!("Can't stage old kit {id}: {e}"))?;
    }
    if let Err(error) = std::fs::rename(&new, &dest) {
        if exists && let Err(restore) = std::fs::rename(&old, &dest) {
            let kept = staging.keep();
            return Err(format!(
                "Can't install {id}: {error}. Restore from {}: {restore}",
                kept.join("old").display()
            ));
        }
        return Err(format!("Can't install {id}: {error}"));
    }
    Ok(id.into())
}

struct InstallLock(PathBuf);

impl Drop for InstallLock {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir(&self.0);
    }
}

fn write_files(root: &Path, files: &[Entry]) -> Result<()> {
    std::fs::create_dir_all(root).map_err(|e| e.to_string())?;
    for (name, bytes, _) in files {
        let path = root.join(name);
        let parent = path.parent().ok_or("Kit entry needs a parent directory")?;
        std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    Ok(())
}

/// Identify API 4 before allowing the legacy ZIP reader to expand the archive.
pub(super) fn read_worker_zip(bytes: &[u8]) -> Result<Option<WorkerPackage>> {
    let Ok(mut archive) = zip::ZipArchive::new(std::io::Cursor::new(bytes)) else {
        return Ok(None);
    };
    let mut prefix = None;
    for index in 0..archive.len() {
        let Ok(file) = archive.by_index_raw(index) else {
            return Ok(None);
        };
        let Ok(path) = file.name() else {
            return Ok(None);
        };
        if path == MANIFEST_FILE {
            prefix = Some(String::new());
            break;
        }
        if let Some((head, tail)) = path.split_once('/')
            && head != "__MACOSX"
            && tail == MANIFEST_FILE
        {
            prefix = Some(format!("{head}/"));
        }
    }
    let Some(prefix) = prefix else {
        return Ok(None);
    };
    let manifest_path = format!("{prefix}{MANIFEST_FILE}");
    let mut manifest = String::new();
    let Ok(file) = archive.by_name(&manifest_path) else {
        return Ok(None);
    };
    if file
        .take(MAX_MANIFEST_BYTES + 1)
        .read_to_string(&mut manifest)
        .is_err()
        || !is_worker_manifest(&manifest)
    {
        return Ok(None);
    }
    let entries = expand_zip(&mut archive, &prefix, MAX_PACKAGE_BYTES)?;
    WorkerPackage::from_files(entries).map(Some)
}

fn expand_zip(
    archive: &mut zip::ZipArchive<std::io::Cursor<&[u8]>>,
    prefix: &str,
    mut budget: u64,
) -> Result<Vec<Entry>> {
    if archive.len() > MAX_FILES {
        return Err("Worker archive has too many entries".into());
    }
    let mut entries = Vec::new();
    for index in 0..archive.len() {
        let file = archive.by_index(index).map_err(|e| e.to_string())?;
        let archive_name = file.name().map_err(|e| e.to_string())?;
        if file.is_symlink() {
            return Err(format!("Worker archive entry {archive_name} is a link"));
        }
        if archive_name.starts_with("__MACOSX/") {
            continue;
        }
        let name = archive_name
            .strip_prefix(prefix)
            .ok_or("Worker archive has multiple roots")?
            .to_owned();
        if file.is_dir() {
            if !name.is_empty() {
                check_inside(name.trim_end_matches('/'))?;
            }
            continue;
        }
        let mode = file.unix_mode();
        let size = file.size();
        if size > budget {
            return Err("Expanded worker archive exceeds byte limit".into());
        }
        let mut contents = Vec::new();
        file.take(size + 1)
            .read_to_end(&mut contents)
            .map_err(|e| format!("{name}: {e}"))?;
        if contents.len() as u64 != size {
            return Err(format!("{name}: invalid expanded size"));
        }
        budget -= size;
        entries.push((name, contents, mode));
    }
    Ok(entries)
}

#[cfg(test)]
mod tests;
