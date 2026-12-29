//! The Kits folder: finding installed kits, which ones are on, and
//! installing a kit from a zip or a folder (kits plan K1; docs/KITS.md).
//!
//! Every kit is one folder inside the Kits folder, named after its id,
//! with `kit.toml` at its top. Installing a kit never turns it on: a kit
//! can run programs, so the user turns it on themselves
//! (`operandi.kit.enable`), and that choice is kept in `kits.toml` beside
//! the Kits folder.
//!
//! **Bundled kits** ship inside the app (Hydra, 2026-11-29): the app vouches
//! for them, so they are on until the user turns one off, and `kits.toml`
//! keeps that choice in `disabled`. A kit the user installs with a bundled
//! kit's id replaces the bundled one (a newer version, say).
use super::kit_partial::Partial;
use super::kit_worker_package::{self, WorkerPackage};
use crate::Result;
use crate::kit_manifest::{self, KitManifest, MANIFEST_FILE};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// A folder found in the Kits folder.
#[derive(Clone, Debug)]
pub struct FoundKit {
    pub dir: PathBuf,
    /// The checked manifest, or why the kit can't load. A kit with only an
    /// index.cfg (reference-style) gets a stand-in
    /// (`kit_reference::stand_in_manifest`).
    pub manifest: std::result::Result<KitManifest, String>,
    /// The parts left out of `manifest` for a mistake in them, a sentence
    /// each (`kit_partial.rs`).
    pub problems: Vec<String>,
    /// The port report of a folder with an index.cfg (kits phase 2).
    pub reference: Option<crate::kit_reference::PortReport>,
    /// Shipped inside the app ([`discover_all`]): on unless turned off.
    pub bundled: bool,
}

impl FoundKit {
    /// An API 4 kit: turned on by approving its files (`KitState::approved`).
    pub fn is_worker(&self) -> bool {
        self.manifest
            .as_ref()
            .is_ok_and(|m| m.kit.api_version == operandi_kit_api::MANIFEST_API)
    }

    /// The kit's id, else its folder name.
    pub fn id(&self) -> String {
        match &self.manifest {
            Ok(m) => m.kit.id.clone(),
            Err(_) => self
                .dir
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
        }
    }
}

/// Every kit folder in `kits_dir`, sorted by folder name. A folder whose
/// manifest is missing or wrong is listed with the reason; a second kit
/// with an id already found, or one in a folder not named after its id,
/// is listed as a problem too. A missing Kits folder means no kits.
///
/// A folder with an index.cfg is a reference-style kit too: read without
/// running anything, it brings its port report. With only an index.cfg
/// its id comes from there and its folder may have any name; unreadable
/// XML makes it "can't load" with the file and line.
pub fn discover(kits_dir: &Path) -> Vec<FoundKit> {
    let Ok(entries) = std::fs::read_dir(kits_dir) else {
        return Vec::new();
    };
    let mut dirs: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        // Hidden folders (.DS_Store's siblings, half-done installs) aren't kits.
        .filter(|p| {
            p.is_dir()
                && !p
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    dirs.sort();
    let mut ids = BTreeSet::new();
    dirs.into_iter()
        .map(|dir| {
            use crate::kit_reference::{self, INDEX_FILE};
            let has_index = dir.join(INDEX_FILE).is_file();
            let mut reference = None;
            let mut problems = Vec::new();
            let manifest = if has_index && !dir.join(MANIFEST_FILE).is_file() {
                kit_reference::read_folder(&dir, None).map(|report| {
                    let m = kit_reference::stand_in_manifest(&report);
                    reference = Some(report);
                    m
                })
            } else {
                read_installed_manifest(&dir).and_then(|partial| {
                    let m = partial.manifest;
                    problems = partial.problems;
                    let folder = dir.file_name().map(|n| n.to_string_lossy().into_owned());
                    if folder.as_deref() != Some(m.kit.id.as_str()) {
                        return Err(format!(
                            "Kit \"{}\" must be in a folder named {}",
                            m.kit.id, m.kit.id
                        ));
                    }
                    if has_index && m.kit.api_version != operandi_kit_api::MANIFEST_API {
                        reference = Some(kit_reference::read_folder(&dir, Some(&m))?);
                    }
                    Ok(m)
                })
            };
            let manifest = manifest.and_then(|m| {
                if !ids.insert(m.kit.id.clone()) {
                    return Err(format!("A second kit with id {}", m.kit.id));
                }
                Ok(m)
            });
            FoundKit {
                dir,
                manifest,
                problems,
                reference,
                bundled: false,
            }
        })
        .collect()
}

fn read_installed_manifest(dir: &Path) -> Result<Partial> {
    if kit_worker_package::is_worker_folder(dir) {
        return WorkerPackage::read_installed(dir).map(|package| Partial {
            manifest: package.manifest,
            problems: package.problems,
        });
    }
    KitManifest::read_installed(dir)
}

/// The user's kits in `kits_dir`, then the app's bundled kits in
/// `bundled_dir` whose id no user kit has (an installed kit replaces the
/// bundled one with its id). A bundled folder that can't load is listed
/// with its reason, as a user kit is.
pub fn discover_all(kits_dir: &Path, bundled_dir: Option<&Path>) -> Vec<FoundKit> {
    let mut found = discover(kits_dir);
    let Some(bundled_dir) = bundled_dir else {
        return found;
    };
    let taken: BTreeSet<String> = found.iter().map(FoundKit::id).collect();
    for mut kit in discover(bundled_dir) {
        if taken.contains(&kit.id()) {
            continue;
        }
        kit.bundled = true;
        found.push(kit);
    }
    found
}

/// Which kits are on: `kits.toml` in the app's data folder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct KitState {
    #[serde(default)]
    pub enabled: BTreeSet<String>,
    /// Kits the person has seen: installed through Operandi, or turned on
    /// or off once. A kit in the Kits folder that is in neither list was
    /// copied there by hand and shows as new (never turned on by itself).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub known: BTreeSet<String>,
    /// Bundled kits the user turned off (they are on otherwise).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub disabled: BTreeSet<String>,
    /// API 4 kits the person approved, with the digest of the files they
    /// approved (`WorkerPackage::digest`). `enabled` says nothing about an
    /// API 4 kit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub approved: BTreeMap<String, String>,
    /// API 4 kits whose author is working on them here: an approval stays
    /// good when their files change. Set only by a person in the Kit
    /// Manager, never by a command.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub developing: BTreeSet<String>,
    /// Kits whose forms and keys the person keeps out of Operandi's own
    /// panels and menus (Kit Manager, "Show in Operandi's panels and
    /// menus"). Their commands still work.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub hidden_interface: BTreeSet<String>,
    /// Command lines of kits' own keys the person turned off, by kit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub keys_off: BTreeMap<String, BTreeSet<String>>,
    /// Approved API 4 kits whose installed files were checked and may run
    /// now. Filled by the app, never saved.
    #[serde(skip)]
    pub checked: BTreeSet<String>,
}

impl KitState {
    /// Whether `kit` is on: a bundled kit unless turned off, an API 4 kit
    /// once its files are checked against its approval, any other kit only
    /// once turned on.
    pub fn is_on(&self, kit: &FoundKit) -> bool {
        let id = kit.id();
        if kit.is_worker() {
            return self.checked.contains(&id);
        }
        if kit.bundled {
            !self.disabled.contains(&id)
        } else {
            self.enabled.contains(&id)
        }
    }

    /// Turn `kit` on or off; false when it already was.
    pub fn set_on(&mut self, kit: &FoundKit, on: bool) -> bool {
        let id = kit.id();
        match (kit.bundled, on) {
            (true, true) => self.disabled.remove(&id),
            (true, false) => self.disabled.insert(id),
            (false, true) => self.enabled.insert(id),
            (false, false) => self.enabled.remove(&id),
        }
    }

    /// Whether API 4 kit `id` may run files with this `digest`.
    pub fn allows(&self, id: &str, digest: &str) -> bool {
        self.approved
            .get(id)
            .is_some_and(|approved| approved == digest || self.developing.contains(id))
    }

    /// Read `path`; a missing or unreadable file means no kit is on (the
    /// safe answer for a file that says which programs may run).
    pub fn read(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|t| toml::from_str(&t).ok())
            .unwrap_or_default()
    }
    /// Whether `id` was never installed, turned on or off through Operandi.
    pub fn is_new(&self, id: &str) -> bool {
        !self.enabled.contains(id) && !self.known.contains(id)
    }
    /// Forget `id` entirely (it was removed).
    pub fn forget(&mut self, id: &str) {
        self.enabled.remove(id);
        self.known.remove(id);
        self.approved.remove(id);
        self.developing.remove(id);
        self.hidden_interface.remove(id);
        self.keys_off.remove(id);
    }
    pub fn write(&self, path: &Path) -> Result<()> {
        let text = toml::to_string(self).map_err(|e| e.to_string())?;
        let header = "# Kits that are on (operandi.kit.enable / operandi.kit.disable), and\n# the ones Operandi has seen (installed, or turned on or off once).\n# approved: API 4 kits, with the files each was approved for.\n";
        operandi_files::write_atomic(path, format!("{header}{text}").as_bytes())
            .map_err(|e| format!("Can't save {}: {e}", path.display()))
    }
}

/// Largest kit zip read: helpers with big libraries (OpenCascade) are a
/// few hundred MB.
const MAX_KIT_ZIP: u64 = 2 * 1024 * 1024 * 1024;

/// The file extension of a kit package: a zip with `kit.toml` at its top
/// (or inside one folder), as `scripts/package-kit.sh` writes it.
pub const PACKAGE_EXTENSION: &str = "opkit";

/// Whether `path` names a kit package (`.opkit`), by its extension.
pub fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(PACKAGE_EXTENSION))
}

/// A kit read from a package or folder, not yet installed: its checked
/// manifest and its files.
pub struct Package {
    pub manifest: KitManifest,
    files: Vec<KitFile>,
}

impl Package {
    /// Read and check the kit in `source` (a `.opkit`, a `.zip` or a kit
    /// folder). Nothing is written.
    pub fn read(source: &Path) -> Result<Self> {
        if kit_worker_package::is_worker_folder(source) {
            return Ok(Self::from_worker(WorkerPackage::read(source)?));
        }
        let files = if source.is_dir() {
            read_folder(source)?
        } else {
            let bytes = operandi_files::read_whole(source, MAX_KIT_ZIP)?;
            if !crate::interchange::zip::is_zip(&bytes) {
                return Err(format!(
                    "{} is neither a kit package (.opkit, .zip) nor a kit folder",
                    source.display()
                ));
            }
            if let Some(package) = kit_worker_package::read_worker_zip(&bytes)? {
                return Ok(Self::from_worker(package));
            }
            unwrap_top_folder(crate::interchange::zip::read_with_modes(&bytes)?)
        };
        let manifest_text = files
            .iter()
            .find(|(name, ..)| name == MANIFEST_FILE)
            .map(|(_, bytes, _)| String::from_utf8_lossy(bytes).into_owned());
        let manifest = match manifest_text {
            Some(text) => KitManifest::parse(&text)?,
            // A reference-style kit: its id comes from its index.cfg.
            None if files
                .iter()
                .any(|(n, ..)| n == crate::kit_reference::INDEX_FILE) =>
            {
                let kit = crate::kit_reference::KitFiles::from_list(
                    files
                        .iter()
                        .map(|(n, b, _)| (n.clone(), b.clone()))
                        .collect(),
                );
                let report = crate::kit_reference::read(&kit, None, std::env::consts::OS)?;
                crate::kit_reference::stand_in_manifest(&report)
            }
            None => {
                return Err(format!(
                    "No {MANIFEST_FILE} or {} at the top of {}",
                    crate::kit_reference::INDEX_FILE,
                    source.display()
                ));
            }
        };
        for (name, ..) in &files {
            kit_manifest::check_inside(name)?;
        }
        Ok(Self { manifest, files })
    }

    fn from_worker(package: WorkerPackage) -> Self {
        let (manifest, files) = package.into_parts();
        Self { manifest, files }
    }

    /// Entries made on Windows, or zipped without modes, carry none: the
    /// declared helpers (importers' and renderers') are always runnable.
    fn make_helpers_runnable(&self, dir: &Path) -> Result<()> {
        let m = &self.manifest;
        let helpers = m.importers.iter().map(|i| &i.helper);
        for table in helpers.chain(m.renderers.iter().map(|r| &r.helper)) {
            for helper in table.values() {
                make_runnable(&dir.join(helper))?;
            }
        }
        Ok(())
    }

    /// The kit's id.
    pub fn id(&self) -> &str {
        &self.manifest.kit.id
    }

    /// Write it into `kits_dir/<id>`; a kit already there is replaced only
    /// with `replace`. Left off. Returns the id.
    pub fn install(&self, kits_dir: &Path, replace: bool) -> Result<String> {
        let id = self.manifest.kit.id.clone();
        let dest = kits_dir.join(&id);
        if dest.exists() && !replace {
            return Err(format!(
                "Kit {id} is already installed; use replace:true to install over it"
            ));
        }
        if self.manifest.kit.api_version == operandi_kit_api::MANIFEST_API {
            kit_worker_package::install(kits_dir, &id, &self.files, replace)?;
            self.make_helpers_runnable(&kits_dir.join(&id))?;
            return Ok(id);
        }
        // Write beside the destination, then swap it in, so a failed install
        // leaves the old kit as it was.
        std::fs::create_dir_all(kits_dir).map_err(|e| e.to_string())?;
        let staging = kits_dir.join(format!(".installing-{id}"));
        let _ = std::fs::remove_dir_all(&staging);
        let written = (|| -> Result<()> {
            for (name, bytes, mode) in &self.files {
                let path = staging.join(name);
                if let Some(parent) = path.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                std::fs::write(&path, bytes).map_err(|e| format!("{}: {e}", path.display()))?;
                // #84: a program the helper runs (a bundled interpreter) keeps
                // the executable bits it had in the zip or the folder.
                if mode.is_some_and(|m| m & 0o111 != 0) {
                    make_runnable(&path)?;
                }
            }
            self.make_helpers_runnable(&staging)
        })();
        if let Err(e) = written {
            let _ = std::fs::remove_dir_all(&staging);
            return Err(e);
        }
        if dest.exists() {
            std::fs::remove_dir_all(&dest).map_err(|e| format!("Can't replace {id}: {e}"))?;
        }
        std::fs::rename(&staging, &dest).map_err(|e| format!("Can't install {id}: {e}"))?;
        Ok(id)
    }
}

/// Install the kit in `source` (a `.opkit`, a `.zip` or a kit folder)
/// into `kits_dir/<id>`. The manifest is checked first; a kit already
/// there is replaced only with `replace`. The kit is left off. Returns
/// its id.
pub fn install(source: &Path, kits_dir: &Path, replace: bool) -> Result<String> {
    Package::read(source)?.install(kits_dir, replace)
}

/// Pack the kit folder `dir` into a package (a zip with the kit at its
/// top, keeping executable bits; version-control folders and Finder
/// litter left out) at `out`, after checking its manifest.
pub fn write_package(dir: &Path, out: &Path) -> Result<()> {
    let files = Package::read(dir)?.files;
    let entries: Vec<(&str, &[u8], Option<u32>)> = files
        .iter()
        .map(|(n, b, m)| (n.as_str(), b.as_slice(), *m))
        .collect();
    let bytes = crate::interchange::zip::write_with_modes(&entries)?;
    std::fs::write(out, bytes).map_err(|e| format!("{}: {e}", out.display()))
}

/// The installed kit `id`'s manifest, if its folder holds a good one.
pub fn installed(kits_dir: &Path, id: &str) -> Option<KitManifest> {
    discover(kits_dir)
        .into_iter()
        .find(|k| k.id() == id)
        .and_then(|k| k.manifest.ok())
}

/// Delete kit `id`'s folder from `kits_dir`. Only a folder directly in
/// the Kits folder named like a kit id is ever deleted.
pub fn remove(kits_dir: &Path, id: &str) -> Result<()> {
    kit_manifest::check_id(id).map_err(|_| format!("\"{id}\" isn't a kit id"))?;
    let dir = kits_dir.join(id);
    if !dir.is_dir() {
        return Err(format!("No kit {id} in the Kits folder"));
    }
    std::fs::remove_dir_all(&dir).map_err(|e| format!("Can't remove kit {id}: {e}"))
}

/// A kit file: path inside the kit (with `/`), contents and Unix mode
/// (when the zip entry or the file system gives one).
type KitFile = crate::interchange::zip::Entry;

/// A kit zip may hold the kit at its top or inside one folder (as
/// zipping a folder does). Drops that folder from every name, and the
/// junk macOS adds to zips. A kit's top has its kit.toml or index.cfg.
pub(crate) fn unwrap_top_folder(files: Vec<KitFile>) -> Vec<KitFile> {
    let files: Vec<_> = files
        .into_iter()
        .filter(|(n, ..)| {
            !n.starts_with("__MACOSX/") && !n.ends_with(".DS_Store") && !n.ends_with('/')
        })
        .collect();
    if files
        .iter()
        .any(|(n, ..)| n == MANIFEST_FILE || n == crate::kit_reference::INDEX_FILE)
    {
        return files;
    }
    let top = files
        .first()
        .and_then(|(n, ..)| n.split_once('/'))
        .map(|(t, _)| format!("{t}/"));
    match top {
        Some(top) if files.iter().all(|(n, ..)| n.starts_with(&top)) => files
            .into_iter()
            .map(|(n, b, m)| (n[top.len()..].to_owned(), b, m))
            .collect(),
        _ => files,
    }
}

/// Names a folder install leaves out: version-control folders and
/// Finder litter. Other dot names stay (#84): Python wheels keep their
/// shared libraries in `.dylibs/`.
pub(super) fn is_junk(name: &str) -> bool {
    matches!(
        name,
        ".DS_Store" | ".git" | ".gitignore" | ".gitattributes" | ".hg" | ".svn" | "__MACOSX"
    ) || name.starts_with("._")
}

/// Every file under `dir` as (relative path with `/`, contents, mode).
fn read_folder(dir: &Path) -> Result<Vec<KitFile>> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d).map_err(|e| format!("{}: {e}", d.display()))? {
            let path = entry.map_err(|e| e.to_string())?.path();
            let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
            if name.as_deref().is_some_and(is_junk) {
                continue;
            }
            if path.is_dir() {
                stack.push(path);
            } else {
                let rel = path
                    .strip_prefix(dir)
                    .map_err(|e| e.to_string())?
                    .components()
                    .map(|c| c.as_os_str().to_string_lossy().into_owned())
                    .collect::<Vec<_>>()
                    .join("/");
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
                out.push((rel, bytes, unix_mode(&path)));
            }
        }
    }
    out.sort();
    Ok(out)
}

#[cfg(unix)]
fn unix_mode(path: &Path) -> Option<u32> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).ok().map(|m| m.permissions().mode())
}

#[cfg(not(unix))]
fn unix_mode(_path: &Path) -> Option<u32> {
    None
}

#[cfg(unix)]
fn make_runnable(path: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    if !path.is_file() {
        // A helper for another platform needn't be in this zip.
        return Ok(());
    }
    let mut perms = std::fs::metadata(path)
        .map_err(|e| e.to_string())?
        .permissions();
    perms.set_mode(perms.mode() | 0o755);
    std::fs::set_permissions(path, perms).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(not(unix))]
fn make_runnable(_path: &Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "[kit]\nid = \"zipped\"\nname = \"Zipped\"\nversion = \"1\"\napi_version = 1\nlicence = \"MIT\"\n";

    fn temp(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("operandi-kitzip-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_zip_installs_with_or_without_a_top_folder() {
        let root = temp("both");
        for (n, prefix) in ["", "zipped-1.0-macos/"].iter().enumerate() {
            let names = [
                format!("{prefix}kit.toml"),
                format!("{prefix}data/readme.txt"),
            ];
            let zip = crate::interchange::zip::write(&[
                (names[0].as_str(), MANIFEST.as_bytes()),
                (names[1].as_str(), b"hello".as_slice()),
                ("__MACOSX/._kit.toml", b"junk".as_slice()),
            ])
            .unwrap();
            let path = root.join(format!("kit{n}.zip"));
            std::fs::write(&path, zip).unwrap();
            let kits = root.join(format!("Kits{n}"));
            assert_eq!(install(&path, &kits, false).unwrap(), "zipped");
            assert_eq!(
                std::fs::read(kits.join("zipped/data/readme.txt")).unwrap(),
                b"hello"
            );
            assert!(!kits.join("zipped/__MACOSX").exists());
        }
    }

    #[test]
    fn a_zip_entry_outside_the_kit_is_refused() {
        let root = temp("escape");
        let zip = crate::interchange::zip::write(&[
            ("kit.toml", MANIFEST.as_bytes()),
            ("../evil.txt", b"x".as_slice()),
        ])
        .unwrap();
        let path = root.join("kit.zip");
        std::fs::write(&path, zip).unwrap();
        let e = install(&path, &root.join("Kits"), false).unwrap_err();
        assert!(e.contains("inside the kit folder"), "{e}");
        assert!(!root.join("evil.txt").exists());
        assert!(!root.join("Kits/zipped").exists());
    }

    const OPKIT: &str = "[kit]\nid = \"packed\"\nname = \"Packed\"\nversion = \"0.2.0\"\napi_version = 1\nlicence = \"MIT\"\n";

    fn opkit(root: &Path, manifest: &str) -> PathBuf {
        let zip = crate::interchange::zip::write(&[
            ("packed-0.2.0/kit.toml", manifest.as_bytes()),
            ("packed-0.2.0/data/a.txt", b"a".as_slice()),
        ])
        .unwrap();
        let path = root.join("packed-0.2.0-macos-aarch64.opkit");
        std::fs::write(&path, zip).unwrap();
        path
    }

    #[test]
    fn an_opkit_is_read_before_anything_is_written_then_installs() {
        let root = temp("opkit");
        let path = opkit(&root, OPKIT);
        assert!(is_package(&path));
        assert!(!is_package(&root.join("x.zip")));
        let kits = root.join("Kits");
        let package = Package::read(&path).unwrap();
        assert_eq!(package.id(), "packed");
        assert_eq!(package.manifest.kit.version, "0.2.0");
        assert!(!kits.exists(), "reading writes nothing");
        assert_eq!(package.install(&kits, false).unwrap(), "packed");
        assert_eq!(std::fs::read(kits.join("packed/data/a.txt")).unwrap(), b"a");
        assert_eq!(installed(&kits, "packed").unwrap().kit.version, "0.2.0");
        let again = install(&path, &kits, false).unwrap_err();
        assert!(again.contains("already installed"), "{again}");
        assert_eq!(install(&path, &kits, true).unwrap(), "packed");
    }

    #[test]
    fn a_bad_package_says_why_and_writes_nothing() {
        let root = temp("badpkg");
        let newer = opkit(&root, &OPKIT.replace("api_version = 1", "api_version = 9"));
        let e = Package::read(&newer).err().unwrap();
        assert!(e.contains("needs kit API 9"), "{e}");
        let junk = root.join("junk.opkit");
        std::fs::write(&junk, b"not a zip").unwrap();
        let e = Package::read(&junk).err().unwrap();
        assert!(e.contains("neither a kit package"), "{e}");
        assert!(!root.join("Kits").exists());
    }

    #[test]
    fn a_folder_packs_into_a_package_that_installs() {
        let root = temp("pack");
        let src = root.join("packed");
        std::fs::create_dir_all(src.join("data")).unwrap();
        std::fs::write(src.join("kit.toml"), OPKIT).unwrap();
        std::fs::write(src.join("data/a.txt"), "a").unwrap();
        std::fs::write(src.join(".DS_Store"), "x").unwrap();
        let out = root.join("packed.opkit");
        write_package(&src, &out).unwrap();
        let kits = root.join("Kits");
        install(&out, &kits, false).unwrap();
        assert!(kits.join("packed/data/a.txt").is_file());
        assert!(!kits.join("packed/.DS_Store").exists());
    }

    #[cfg(unix)]
    fn runnable(path: &Path) -> bool {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(path).unwrap().permissions().mode() & 0o111 != 0
    }

    #[cfg(unix)]
    #[test]
    fn a_zip_keeps_the_executable_bits_it_was_made_with() {
        // #84: the helper's launcher runs a bundled interpreter, which must
        // stay runnable though the manifest doesn't name it.
        let root = temp("modes");
        let zip = crate::interchange::zip::write_with_modes(&[
            ("kit.toml", MANIFEST.as_bytes(), Some(0o100644)),
            (
                "bin/python/bin/python3",
                b"#!/bin/sh\n".as_slice(),
                Some(0o100755),
            ),
            ("bin/python/lib/site.py", b"".as_slice(), Some(0o100644)),
            ("data/readme.txt", b"hi".as_slice(), None),
        ])
        .unwrap();
        let path = root.join("kit.zip");
        std::fs::write(&path, zip).unwrap();
        let kits = root.join("Kits");
        install(&path, &kits, false).unwrap();
        let kit = kits.join("zipped");
        assert!(runnable(&kit.join("bin/python/bin/python3")));
        assert!(!runnable(&kit.join("bin/python/lib/site.py")));
        assert!(!runnable(&kit.join("data/readme.txt")));
    }

    #[test]
    fn a_folder_install_keeps_dot_folders_but_not_junk() {
        // #84: wheels keep their libraries in `.dylibs/`.
        let root = temp("dots");
        let src = root.join("src");
        let libs = src.join("bin/python/lib/numpy/.dylibs");
        std::fs::create_dir_all(&libs).unwrap();
        std::fs::create_dir_all(src.join(".git")).unwrap();
        std::fs::write(src.join("kit.toml"), MANIFEST).unwrap();
        std::fs::write(libs.join("libgfortran.dylib"), b"lib").unwrap();
        std::fs::write(src.join(".git/HEAD"), b"ref").unwrap();
        std::fs::write(src.join(".DS_Store"), b"x").unwrap();
        std::fs::write(src.join("bin/._kit.toml"), b"x").unwrap();
        let kits = root.join("Kits");
        install(&src, &kits, false).unwrap();
        let kit = kits.join("zipped");
        assert!(
            kit.join("bin/python/lib/numpy/.dylibs/libgfortran.dylib")
                .is_file()
        );
        assert!(!kit.join(".git").exists());
        assert!(!kit.join(".DS_Store").exists());
        assert!(!kit.join("bin/._kit.toml").exists());
    }

    #[cfg(unix)]
    #[test]
    fn a_folder_install_keeps_executable_bits() {
        use std::os::unix::fs::PermissionsExt;
        let root = temp("folder-modes");
        let src = root.join("src");
        std::fs::create_dir_all(src.join("bin")).unwrap();
        std::fs::write(src.join("kit.toml"), MANIFEST).unwrap();
        let tool = src.join("bin/tool");
        std::fs::write(&tool, b"#!/bin/sh\n").unwrap();
        std::fs::set_permissions(&tool, std::fs::Permissions::from_mode(0o755)).unwrap();
        let kits = root.join("Kits");
        install(&src, &kits, false).unwrap();
        assert!(runnable(&kits.join("zipped/bin/tool")));
        assert!(!runnable(&kits.join("zipped/kit.toml")));
    }
}
