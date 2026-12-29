//! Hydra render-delegate plug-ins from other kits (`[hydra]` in
//! `kit.toml`, kit API 3; docs/KITS.md, "Hydra plug-ins").
//!
//! The bundled Hydra kit (`kits/hydra`) renders with whatever Hydra
//! render delegates its helper finds. A separate kit can add one: it
//! carries the plug-in in a folder (`plugins`) and, when the plug-in needs
//! a library the user installs themself (Arnold's `libai`), declares that
//! library (`[[hydra.library]]`). Operandi then hands the Hydra kit's
//! helper two lists in its environment:
//!
//! - [`PLUGIN_PATHS_ENV`]: the plug-in folders of the kits that are on;
//! - [`LIBRARIES_ENV`]: the library files to load before them.
//!
//! The helper loads the libraries (`dlopen` with `RTLD_GLOBAL`,
//! `LoadLibrary`) and registers the folders with OpenUSD, so a plug-in
//! needs no path to the library baked in and nothing closed source ever
//! ships with Operandi or the kit. A kit whose library can't be found
//! adds no plug-ins and reports why; Preferences > Rendering shows each
//! declared library's folder ([`library_checks`]).
use crate::Result;
use crate::kit_folder::{FoundKit, KitState};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};

/// The kit whose helper gets the plug-ins: the bundled Hydra kit.
pub const HOST_KIT: &str = "hydra";

/// Environment variable with the plug-in folders, joined like `PATH`.
pub const PLUGIN_PATHS_ENV: &str = "OPERANDI_HYDRA_PLUGIN_PATHS";

/// Environment variable with the library files to load first, joined
/// like `PATH`.
pub const LIBRARIES_ENV: &str = "OPERANDI_HYDRA_LIBRARIES";

/// Operating-system keys a library's `file` and `search` tables use
/// (Rust's `std::env::consts::OS`): a library's file name depends on
/// the system, not the processor.
pub const LIBRARY_OSES: [&str; 3] = ["linux", "macos", "windows"];

/// Longest preference key: it names a saved preference.
const MAX_PREF_LEN: usize = 32;

/// How much of a library file is read at once when looking for its
/// version (libai is about 350 MB; the version sits about halfway).
const SCAN_CHUNK: usize = 8 << 20;

/// Longest version text read after the marker (`7.5.4.2`).
const MAX_VERSION_LEN: usize = 24;

/// `[hydra]`: Hydra plug-ins this kit adds to the Hydra kit's helper.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HydraDecl {
    /// A folder inside the kit that OpenUSD reads plug-in descriptions
    /// from (a `plugInfo.json` at its top, as in `usd-plugins`).
    pub plugins: String,
    /// Libraries the plug-ins need that the user installs separately.
    #[serde(default, rename = "library")]
    pub libraries: Vec<HydraLibraryDecl>,
}

/// One `[[hydra.library]]`: a library the user installs (Arnold), found
/// by a folder Preferences > Rendering shows.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HydraLibraryDecl {
    /// What the user knows it as (`Arnold`): the preference reads
    /// "<name> Folder".
    pub name: String,
    /// The saved preference holding the folder (`arnold_folder`). Kits
    /// naming the same key share the folder.
    pub pref: String,
    /// The library file inside the folder, per system (`macos =
    /// "bin/libai.dylib"`). A folder is valid when it has this file.
    pub file: BTreeMap<String, String>,
    /// Folders to try when the preference is empty, per system: `~` is
    /// the home folder and `*` matches within one folder name
    /// (`/Applications/Autodesk/Arnold*`).
    #[serde(default)]
    pub search: BTreeMap<String, Vec<String>>,
    /// Text in the library file just before its version number
    /// (`core-` for `core-7.5.4.2`), so Operandi can show the version.
    #[serde(default)]
    pub version_marker: Option<String>,
    /// The version the plug-ins were built for (`7.5`): a library whose
    /// version doesn't start with it gets a warning.
    #[serde(default)]
    pub built_for: Option<String>,
}

impl HydraDecl {
    /// Check a manifest's `[hydra]` table.
    pub fn check(&self, api_version: u32) -> Result<()> {
        if api_version < crate::kit_manifest::RENDERER_API {
            return Err(format!(
                "[hydra] needs kit API {0} (api_version = {0})",
                crate::kit_manifest::RENDERER_API
            ));
        }
        crate::kit_manifest::check_inside(&self.plugins)
            .map_err(|e| format!("[hydra] plugins: {e}"))?;
        let mut prefs = std::collections::BTreeSet::new();
        for lib in &self.libraries {
            lib.check()?;
            if !prefs.insert(lib.pref.as_str()) {
                return Err(format!("[hydra] names the library pref {} twice", lib.pref));
            }
        }
        Ok(())
    }
}

impl HydraLibraryDecl {
    fn check(&self) -> Result<()> {
        let who = format!("[[hydra.library]] \"{}\"", self.name);
        if self.name.trim().is_empty() {
            return Err("A [[hydra.library]] needs a name".into());
        }
        let shaped = !self.pref.is_empty()
            && self.pref.len() <= MAX_PREF_LEN
            && self.pref.starts_with(|c: char| c.is_ascii_lowercase())
            && self
                .pref
                .chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_');
        if !shaped {
            return Err(format!(
                "{who}: pref must be 1 to {MAX_PREF_LEN} lower-case letters, digits or _, starting with a letter"
            ));
        }
        if self.file.is_empty() {
            return Err(format!("{who} names no file"));
        }
        for (os, file) in &self.file {
            check_os(&who, os)?;
            crate::kit_manifest::check_inside(file).map_err(|e| format!("{who}: {e}"))?;
        }
        for (os, patterns) in &self.search {
            check_os(&who, os)?;
            if patterns.iter().any(|p| p.trim().is_empty()) {
                return Err(format!("{who}: an empty search folder"));
            }
        }
        if let Some(v) = &self.built_for
            && !is_version(v)
        {
            return Err(format!(
                "{who}: built_for must be a version such as 7.5, not \"{v}\""
            ));
        }
        if self.version_marker.as_deref() == Some("") {
            return Err(format!("{who}: version_marker can't be empty"));
        }
        Ok(())
    }

    /// The library file for this system, relative to its folder.
    pub fn file_here(&self) -> Option<&str> {
        self.file.get(std::env::consts::OS).map(String::as_str)
    }

    /// Whether `folder` holds the library for this system.
    pub fn valid_folder(&self, folder: &Path) -> bool {
        self.file_here().is_some_and(|f| folder.join(f).is_file())
    }

    /// The install folder for a folder the user chose: `chosen` itself
    /// when it holds the library, else the nearest folder above it that
    /// does, up to as many levels as the library file sits deep (`bin`
    /// for `bin/3Delight.dll`). A folder panel shows folders only, so
    /// people often pick the folder the library sits in; that one works
    /// too. `chosen` unchanged when nothing above it fits either.
    pub fn install_folder(&self, chosen: &Path) -> PathBuf {
        let depth = self
            .file_here()
            .map_or(0, |f| Path::new(f).components().count().saturating_sub(1));
        chosen
            .ancestors()
            .take(depth + 1)
            .find(|f| self.valid_folder(f))
            .unwrap_or(chosen)
            .to_path_buf()
    }

    /// The first valid folder of the `search` list: one whose version
    /// matches `built_for` if any does, else the newest by name.
    pub fn find_folder(&self, home: Option<&Path>) -> Option<PathBuf> {
        let patterns = self.search.get(std::env::consts::OS)?;
        let mut found: Vec<PathBuf> = patterns
            .iter()
            .flat_map(|p| expand(p, home))
            .filter(|f| self.valid_folder(f))
            .collect();
        found.sort_by(|a, b| natural_cmp(&b.to_string_lossy(), &a.to_string_lossy()));
        found.dedup();
        let matching = found
            .iter()
            .find(|f| self.version_in(f).is_some_and(|v| self.matches(&v)));
        matching.or(found.first()).cloned()
    }

    /// The library's version in `folder`, when it has a marker.
    pub fn version_in(&self, folder: &Path) -> Option<String> {
        let marker = self.version_marker.as_deref()?;
        scan_version(&folder.join(self.file_here()?), marker)
    }

    /// Whether `version` is one the plug-ins were built for (always, when
    /// the kit doesn't say).
    pub fn matches(&self, version: &str) -> bool {
        self.built_for.as_deref().is_none_or(|want| {
            version == want
                || version
                    .strip_prefix(want)
                    .is_some_and(|rest| rest.starts_with('.'))
        })
    }
}

fn check_os(who: &str, os: &str) -> Result<()> {
    if LIBRARY_OSES.contains(&os) {
        Ok(())
    } else {
        Err(format!(
            "{who}: unknown system \"{os}\" (use {})",
            LIBRARY_OSES.join(", ")
        ))
    }
}

/// Digits separated by single dots (`7.5`, `7.5.4.2`).
fn is_version(v: &str) -> bool {
    !v.is_empty()
        && v.split('.')
            .all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
}

/// The folders a search pattern names that exist: `~` at the start is
/// `home`; `*` matches any run of characters within one folder name.
pub fn expand(pattern: &str, home: Option<&Path>) -> Vec<PathBuf> {
    let pattern = pattern.trim_end_matches(['/', '\\']);
    let start = match pattern.strip_prefix('~') {
        Some(rest) => match home {
            Some(h) => h.join(rest.trim_start_matches(['/', '\\'])),
            None => return Vec::new(),
        },
        None => PathBuf::from(pattern),
    };
    let mut paths = vec![PathBuf::new()];
    for part in start.components() {
        let text = part.as_os_str().to_string_lossy();
        if !text.contains('*') {
            paths = paths.into_iter().map(|p| p.join(part)).collect();
            continue;
        }
        paths = paths
            .into_iter()
            .flat_map(|p| matching_children(&p, &text))
            .collect();
    }
    paths.retain(|p| p.is_dir());
    paths
}

fn matching_children(dir: &Path, pattern: &str) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .filter_map(|e| e.ok())
        .filter(|e| wildcard(pattern, &e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect()
}

/// `*` matches any run of characters; everything else itself.
fn wildcard(pattern: &str, name: &str) -> bool {
    let mut parts = pattern.split('*');
    let first = parts.next().unwrap_or("");
    let Some(mut rest) = name.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = parts.collect();
    for (i, part) in parts.iter().enumerate() {
        if i + 1 == parts.len() {
            return rest.ends_with(part);
        }
        match rest.find(part) {
            Some(at) => rest = &rest[at + part.len()..],
            None => return false,
        }
    }
    rest.is_empty()
}

/// Compare names with their digit runs as numbers (`7.10` after `7.9`).
fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    fn split(s: &str) -> Vec<(bool, &str)> {
        let mut out = Vec::new();
        let mut start = 0;
        let bytes = s.as_bytes();
        for i in 1..=bytes.len() {
            if i == bytes.len() || bytes[i].is_ascii_digit() != bytes[start].is_ascii_digit() {
                out.push((bytes[start].is_ascii_digit(), &s[start..i]));
                start = i;
            }
        }
        out
    }
    let (a, b) = (split(a), split(b));
    for (x, y) in a.iter().zip(&b) {
        let order = match (x, y) {
            ((true, x), (true, y)) => x
                .trim_start_matches('0')
                .len()
                .cmp(&y.trim_start_matches('0').len())
                .then_with(|| x.trim_start_matches('0').cmp(y.trim_start_matches('0'))),
            ((_, x), (_, y)) => x.cmp(y),
        };
        if order.is_ne() {
            return order;
        }
    }
    a.len().cmp(&b.len())
}

/// Versions already read, by file, size and modification time: reading
/// a 350 MB library takes a moment, so each is read once.
type VersionMemo = BTreeMap<(PathBuf, u64, Option<std::time::SystemTime>), Option<String>>;
static VERSIONS: Mutex<VersionMemo> = Mutex::new(BTreeMap::new());

/// The first `<marker><digits and dots>` in `file`, as `7.5.4.2`.
pub fn scan_version(file: &Path, marker: &str) -> Option<String> {
    let meta = std::fs::metadata(file).ok()?;
    let key = (file.to_path_buf(), meta.len(), meta.modified().ok());
    if let Some(v) = VERSIONS.lock().unwrap_or_else(|e| e.into_inner()).get(&key) {
        return v.clone();
    }
    let found = scan_file(file, marker.as_bytes());
    VERSIONS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(key, found.clone());
    found
}

fn scan_file(file: &Path, marker: &[u8]) -> Option<String> {
    use std::io::Read;
    let mut f = std::fs::File::open(file).ok()?;
    // Each chunk keeps the end of the one before, so a marker split
    // across two reads is still found.
    let keep = marker.len() + MAX_VERSION_LEN;
    let mut buf = vec![0u8; SCAN_CHUNK + keep];
    let mut held = 0;
    loop {
        let n = f.read(&mut buf[held..]).ok()?;
        let end = held + n;
        if let Some(v) = version_after(&buf[..end], marker, n == 0) {
            return Some(v);
        }
        if n == 0 {
            return None;
        }
        let tail = end.saturating_sub(keep);
        buf.copy_within(tail..end, 0);
        held = end - tail;
    }
}

/// The version after the first marker in `bytes` followed by a digit.
/// Unless `last`, a version running into the buffer's end isn't trusted
/// (the next read finishes it).
fn version_after(bytes: &[u8], marker: &[u8], last: bool) -> Option<String> {
    let mut from = 0;
    while let Some(at) = find(&bytes[from..], marker) {
        let start = from + at + marker.len();
        let len = bytes[start..]
            .iter()
            .take(MAX_VERSION_LEN)
            .take_while(|b| b.is_ascii_digit() || **b == b'.')
            .count();
        if start + len == bytes.len() && !last {
            return None;
        }
        let v = String::from_utf8_lossy(&bytes[start..start + len]);
        let v = v.trim_end_matches('.');
        if is_version(v) && v.contains('.') {
            return Some(v.to_owned());
        }
        from = start;
    }
    None
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return None;
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

/// What Preferences > Rendering shows for one declared library.
#[derive(Clone, Debug, PartialEq)]
pub struct LibraryCheck {
    pub kit_id: String,
    pub kit_name: String,
    pub decl: HydraLibraryDecl,
    /// The folder in use: the preference, else the one found.
    pub folder: Option<PathBuf>,
    /// The preference is empty and `folder` was found by searching.
    pub automatic: bool,
    /// The library's version, when it could be read.
    pub version: Option<String>,
    /// Why the kit's plug-ins aren't used (no folder, no library).
    pub problem: Option<String>,
    /// A version that isn't the one the plug-ins were built for.
    pub warning: Option<String>,
}

impl LibraryCheck {
    /// Check `decl` with the chosen folder (`None`: search).
    pub fn new(
        kit: &FoundKit,
        kit_name: &str,
        decl: &HydraLibraryDecl,
        chosen: Option<&Path>,
    ) -> Self {
        let automatic = chosen.is_none();
        let folder = match chosen {
            Some(f) => Some(decl.install_folder(f)),
            None => decl.find_folder(home_folder().as_deref()),
        };
        let name = &decl.name;
        let mut check = LibraryCheck {
            kit_id: kit.id(),
            kit_name: kit_name.to_owned(),
            decl: decl.clone(),
            folder: folder.clone(),
            automatic,
            version: None,
            problem: None,
            warning: None,
        };
        let Some(file) = decl.file_here() else {
            check.problem = Some(format!("{name} isn't available for this system"));
            return check;
        };
        let Some(folder) = folder else {
            check.problem = Some(format!(
                "{name} wasn't found. Install it, then choose its folder in Preferences > Rendering."
            ));
            return check;
        };
        if !decl.valid_folder(&folder) {
            check.problem = Some(format!("{} has no {file}", folder.display()));
            return check;
        }
        check.version = decl.version_in(&folder);
        if let (Some(v), Some(want)) = (&check.version, &decl.built_for)
            && !decl.matches(v)
        {
            check.warning = Some(format!(
                "This is {name} {v}; the {} kit was built for {name} {want}. It may not load.",
                check.kit_name
            ));
        }
        check
    }
}

/// The user's home folder.
pub fn home_folder() -> Option<PathBuf> {
    std::env::home_dir()
}

static FOLDERS: RwLock<BTreeMap<String, PathBuf>> = RwLock::new(BTreeMap::new());
static CHECKS: RwLock<Vec<LibraryCheck>> = RwLock::new(Vec::new());

/// Set the folders the user chose, by `pref` key (Preferences >
/// Rendering). Takes effect when kits load next.
pub fn set_library_folders(folders: BTreeMap<String, PathBuf>) {
    *FOLDERS.write().unwrap_or_else(|e| e.into_inner()) = folders;
}

/// The folders the user chose, by `pref` key.
pub fn library_folders() -> BTreeMap<String, PathBuf> {
    FOLDERS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Each library the kits that are on declare, as the last load found it.
pub fn library_checks() -> Vec<LibraryCheck> {
    CHECKS.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// What the Hydra kit's helper gets from the other kits.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HydraEnv {
    /// Environment variables for the helper.
    pub env: Vec<(String, String)>,
    /// Kits whose plug-ins were left out, and why.
    pub problems: Vec<String>,
    pub checks: Vec<LibraryCheck>,
}

/// The plug-in folders and libraries of the kits in `kits` that `state`
/// has on, with the library folders in `folders` (by `pref`). A kit
/// whose plug-in folder or library is missing is left out.
pub fn helper_env_with(
    kits: &[FoundKit],
    state: &KitState,
    folders: &BTreeMap<String, PathBuf>,
) -> HydraEnv {
    let mut out = HydraEnv::default();
    let mut plugins = Vec::new();
    let mut libraries = Vec::new();
    for found in kits.iter().filter(|k| state.is_on(k)) {
        let Ok(manifest) = &found.manifest else {
            continue;
        };
        let Some(hydra) = &manifest.hydra else {
            continue;
        };
        let id = found.id();
        let checks: Vec<LibraryCheck> = hydra
            .libraries
            .iter()
            .map(|d| {
                LibraryCheck::new(
                    found,
                    &manifest.kit.name,
                    d,
                    folders.get(&d.pref).map(PathBuf::as_path),
                )
            })
            .collect();
        let folder = found.dir.join(&hydra.plugins);
        let missing = checks.iter().find_map(|c| c.problem.clone());
        out.checks.extend(checks.iter().cloned());
        if let Some(why) = missing {
            out.problems.push(format!("Kit {id}: {why}"));
            continue;
        }
        if !folder.is_dir() {
            out.problems.push(format!(
                "Kit {id}: its plug-in folder {} is missing",
                hydra.plugins
            ));
            continue;
        }
        plugins.push(folder);
        for c in &checks {
            if let (Some(dir), Some(file)) = (&c.folder, c.decl.file_here()) {
                libraries.push(dir.join(file));
            }
        }
    }
    for (name, list) in [(PLUGIN_PATHS_ENV, plugins), (LIBRARIES_ENV, libraries)] {
        if list.is_empty() {
            continue;
        }
        if let Ok(joined) = std::env::join_paths(list) {
            out.env
                .push((name.to_owned(), joined.to_string_lossy().into_owned()));
        }
    }
    out
}

/// [`helper_env_with`] using the folders [`set_library_folders`] set;
/// remembers the checks for [`library_checks`].
pub fn helper_env(kits: &[FoundKit], state: &KitState) -> HydraEnv {
    let env = helper_env_with(kits, state, &library_folders());
    *CHECKS.write().unwrap_or_else(|e| e.into_inner()) = env.checks.clone();
    env
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wildcards_match_within_a_name() {
        assert!(wildcard("Arnold*", "Arnold-7.5.4.2-darwin"));
        assert!(wildcard("Arnold-*-darwin", "Arnold-7.5.4.2-darwin"));
        assert!(!wildcard("Arnold-*-linux", "Arnold-7.5.4.2-darwin"));
        assert!(wildcard("*", "anything"));
        assert!(!wildcard("arnold*", "Arnold"));
    }

    #[test]
    fn natural_order_reads_numbers() {
        use std::cmp::Ordering::*;
        assert_eq!(natural_cmp("Arnold-7.10", "Arnold-7.9"), Greater);
        assert_eq!(natural_cmp("Arnold-7.5", "Arnold-7.5"), Equal);
        assert_eq!(natural_cmp("a", "b"), Less);
    }

    #[test]
    fn versions_are_read_after_their_marker() {
        let bytes = b"xxcore-zz\0core-7.5.4.2-839e0f5e\0";
        assert_eq!(
            version_after(bytes, b"core-", true).as_deref(),
            Some("7.5.4.2")
        );
        assert_eq!(version_after(b"core-7", b"core-", false), None);
        assert_eq!(version_after(b"nothing", b"core-", true), None);
    }

    /// A library declared for every system at `bin/<name>`, so the
    /// test reads the same on each.
    fn bin_library() -> HydraLibraryDecl {
        let file = LIBRARY_OSES
            .iter()
            .map(|os| (os.to_string(), "bin/renderer.lib".to_string()))
            .collect();
        HydraLibraryDecl {
            name: "Renderer".into(),
            pref: "renderer_folder".into(),
            file,
            search: BTreeMap::new(),
            version_marker: None,
            built_for: None,
        }
    }

    /// Picking the folder the library sits in (`bin`), which is what a
    /// folder panel that hides files invites, finds the install above.
    #[test]
    fn the_library_folder_itself_leads_to_the_install_folder() {
        let dir = std::env::temp_dir().join(format!("oc-hydra-install-{}", std::process::id()));
        let bin = dir.join("bin");
        std::fs::create_dir_all(bin.join("deeper")).unwrap();
        std::fs::write(bin.join("renderer.lib"), b"lib").unwrap();
        let decl = bin_library();
        assert_eq!(decl.install_folder(&dir), dir);
        assert_eq!(decl.install_folder(&bin), dir);
        // Only as far up as the file sits deep: two levels is too far.
        let deeper = bin.join("deeper");
        assert_eq!(decl.install_folder(&deeper), deeper);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_marker_split_across_chunks_is_found() {
        let dir = std::env::temp_dir().join(format!("oc-hydra-scan-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("lib.bin");
        let mut data = vec![b'x'; SCAN_CHUNK - 3];
        data.extend_from_slice(b"core-7.5.4.2\0");
        std::fs::write(&file, &data).unwrap();
        assert_eq!(scan_file(&file, b"core-").as_deref(), Some("7.5.4.2"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
